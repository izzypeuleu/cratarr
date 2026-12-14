<script lang="ts">
  // Global search's results (decision 0072): a group per kind, every kind wherever it opens (0.19.1, the owner, 2026-12-08: not
  // coupled to the page it opens from; the page's own search stays its filter), a few of each, why each is there; the server's (the library, what is not in it) and the browser's (pages, Settings'
  // parts; lib/everywhere), as lib/globalSearch holds them. Shown as the page's or the panel's Everywhere (the owner,
  // 2026-10-25: the globe beside the search, lib/ContentControls), or as Home's own. Three tiers (decision 0076): the library,
  // what is known elsewhere, Beyond (MusicBrainz, and Discogs with 0.9.13's server) asked once the words settle; each
  // group's heading opens it whole (Show all), Beyond's in place (0.19's fold of Find more music: its artists, all its records,
  // more as it scrolls); nothing in Cratarr, Beyond whole at once under that line. First, where
  // the server makes them (0.11) and the words read as a crate of two kinds or more that holds a track, that crate as a
  // card (lib/SearchCrateCard, mockup 1a; every page's own search leads with it too, App); else no crate at all. A
  // result's long-press, right-click or ⋮ opens its own menu, as the same thing's does in any list (decision 0058).
  import { fromAction } from 'svelte/attachments';
  import { includeArtist, takeBackExcluded } from './api';
  import { longpress } from './longpress';
  import WorkMenu from './WorkMenu.svelte';
  import WorkSheet from './WorkSheet.svelte';
  import { loadExcludedArtists } from './excludedArtists.svelte';
  const EVERYWHERE = 'excluded-everywhere:';
  import Cover from './Cover.svelte';
  import CoverStatus from './CoverStatus.svelte';
  import CoverBusy from './CoverBusy.svelte';
  import Icon from './Icon.svelte';
  import { beyondAgain, beyondAlbum, globalAsked, globalFailed, globalGroups, globalSearch, leaveSearch, loadAll, moreBeyond, openBeyond, rememberSearch, searchAgain, showAll, type Found, type FoundGroup } from './globalSearch.svelte';
  import type { BeyondArtist } from './api';
  import MenuEntry from './MenuEntry.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import Row from './Row.svelte';
  import SectionHead from './SectionHead.svelte';
  import { artistSubject, viewFor, viewFound, viewOver } from './panel.svelte';
  import { artistLabel, artistOpen, ownArtistId } from './artistIds';
  import { artistRow } from './artistCache';
  import { artistsOf, labelsOf } from './cache.svelte';
  import { labelOf, labelSubject } from './labelPage';
  import { libraryDots, openArtistPage, openNotHad } from './albums.svelte';
  import type { Openable } from './openRecord';
  import { pageView } from './pageView.svelte';
  import { quickOn } from './quickCrates.svelte';
  import { matchLine, type SearchResult } from './search';
  import { withEditions } from './recordPage';
  import Asking from './Asking.svelte';
  import Notice from './Notice.svelte';
  import { reach } from './reach.svelte';
  import { keepWhile } from './keepWhile.svelte';
  import { toast } from './toast.svelte';
  import AlbumMenu from './AlbumMenu.svelte';
  import RecordMenu, { opensRecord } from './sheet/Record.svelte';
  import ArtistRowMenu from './ArtistRowMenu.svelte';
  import SearchCrateCard from './SearchCrateCard.svelte';
  import SubjectMenu from './SubjectMenu.svelte';
  import LabelSheet from './LabelSheet.svelte';
  import TrackMenu from './TrackMenu.svelte';

  const q = $derived(pageView.query.trim());
  const groups = $derived(globalGroups());
  const asked = $derived(globalAsked());
  // Failed for these words: said with Try again over what shows, never the wait for ever (the owner, 2026-11-02).
  const failed = $derived(globalFailed());
  // The server's answer for the words as they are now not in (lib/loader, the one rule): the groups as they were shown,
  // then the loader in their place.
  const kept = keepWhile(() => groups, () => !!q && !asked && !failed, () => q);
  const shownGroups = $derived(kept.loader ? [] : kept.value);
  /** What shows at once: Show all's kind whole, else every group's. */
  const shownItems = $derived(globalSearch.all ? (globalSearch.allFound?.items ?? []) : shownGroups.flatMap((g) => g.items));
  /** Cratarr's own artists shown, by their id where the server gives one (SCENARIOS-DC3 LVA.2's row): their one entry, kept current
   *  while shown, so a rename or a picture picked shows on their row as on their page. */
  const foundArtists = artistsOf(() => shownItems.flatMap((x) => ownArtistId(x) ?? []));
  /** An artist's row: whom it opens, their name, number and picture, from their entry where it is known (lib/artistCache). */
  function rowOf(it: Found) {
    const own = ownArtistId(it);
    return artistRow({ title: it.title, id: own, number: it.number, cover: it.cover }, own ? foundArtists.of(own) : null);
  }
  /** Labels shown (D1): each by its id through the one label cache, read from search's place, kept current while shown; one joined
   *  into another opens the one it went into (LVA.3). */
  const foundLabels = labelsOf(() => shownItems.flatMap((x) => labelOf(x.subject) ?? []));
  /** The label a row opens: its own, or the one it was joined into. */
  const labelOfRow = (it: Found): string | null => {
    const id = labelOf(it.subject);
    return id ? (foundLabels.of(id)?.id ?? id) : null;
  };
  /** The artists' names shown at once: one of them shared by two shows each one's number (W10, lib/artistIds). */
  const artistNames = $derived(shownItems.filter((x) => x.kind === 'artist').map((x) => rowOf(x).name));
  // An album's or a track's libraries, as dots after its title, as the Library's lists show them (0.9.5): from its
  // album's subject (`album:<source>/<id>`), the Library's list knowing which libraries hold each.
  function dotsOfResult(it: SearchResult) {
    if (it.kind !== 'album' && it.kind !== 'track') return [];
    const m = /^album:([^/]+)\/(.+)$/.exec(it.subject);
    return m ? libraryDots(m[1], { id: m[2] }) : [];
  }

  // A tap: a page or a part where it shows (the words kept, so it narrows to them), an album not in the library its
  // record's page (W9, lib/openRecord), what Discover left out its menu (Take back), the rest in the panel.
  /** The result being opened: a row no record holds yet, made one first. */
  let finding = $state<string | null>(null);
  async function openNotHere(it: SearchResult, x: Openable) {
    if (finding) return;
    finding = it.subject;
    try {
      await openNotHad(x);
    } catch (e) {
      toast.fail(e, "It couldn't be opened");
    } finally {
      finding = null;
    }
  }
  let leftOut = $state<SearchResult | null>(null);
  // A result tapped empties the search (the owner, 2026-10-25: it stayed in the field over the panel it opened); a set
  // found deep opens whole, its matched tracks marked and the first in view (plans.md 0.19), as the page's own deep find.
  const DEEP_KINDS = ['album', 'artist', 'playlist', 'crate'];
  const KNOWN = ['spotify', 'suggested', 'requested'];
  const deep = (it: SearchResult) => DEEP_KINDS.includes(it.kind) && it.matched.some((m) => m.on !== 'name');
  /** A work found (0.12): its sheet over the results, which stay; its menu (a long-press, a right-click or ⋮). */
  let workOpen = $state<{ mbid: string; title: string } | null>(null);
  let workMenu = $state<{ mbid: string; title: string } | null>(null);
  const workOf = (it: SearchResult) => ({ mbid: it.subject.slice('work:'.length), title: it.title });
  /** The panel a result opens by its subject, where it opens one (lib/navStep: one showing already lets the search go at
   *  once); none for an address, a sheet, or one opened as a record not here. */
  const panelOf = (it: Found): string | undefined => {
    if (it.subject.startsWith('#') || it.kind === 'excluded' || it.kind === 'beyond' || (KNOWN.includes(it.kind) && !it.subject.startsWith('album:'))) return undefined;
    if (it.kind === 'track' && it.track) return it.subject;
    if (ownArtistId(it)) return artistSubject('cratarr', rowOf(it).id ?? ownArtistId(it)!);
    if (labelOfRow(it)) return labelSubject(labelOfRow(it)!);
    return it.subject;
  };
  function open(it: Found) {
    if (it.kind === 'work') return void (workOpen = workOf(it));
    const goes = panelOf(it);
    leaveSearch(goes);
    if (it.subject.startsWith('#')) location.hash = it.subject;
    else if (it.kind === 'excluded') leftOut = it;
    // Known elsewhere by no record (a missing record, or a request of one, is `album:cratarr/al-<n>`, C53b: opened as any): by
    // its release group where its subject carries one, else its Bandcamp album.
    else if (KNOWN.includes(it.kind) && !it.subject.startsWith('album:')) {
      const rg = /^[a-z]+:([0-9a-f-]{36})$/.exec(it.subject)?.[1] ?? null;
      void openNotHere(it, { release_group: rg, title: it.title, artist: it.artist ?? '', bandcamp: it.bandcamp });
    }
    else if (it.kind === 'beyond') {
      const a = beyondAlbum(it.subject);
      if (a) void openNotHere(it, { record: a.record, release_group: a.release_group, discogs_master: a.discogs, title: a.title, artist: a.artist, year: a.year, bandcamp: it.bandcamp });
    }
    else if (it.kind === 'track' && it.track) viewFor(it.subject, it.track);
    else if (deep(it) && goes) viewFound(goes, q);
    // Cratarr's own artist by their id (W10): two of one name are two pages; one joined into another, that one (LVA.3).
    else if (ownArtistId(it)) viewOver(artistSubject('cratarr', rowOf(it).id ?? ownArtistId(it)!));
    // A label by its id (LBL.3): its page, the one it was joined into where it was.
    else if (labelOfRow(it)) viewOver(labelSubject(labelOfRow(it)!));
    else viewOver(it.subject);
  }
  async function takeBack(it: SearchResult) {
    leftOut = null;
    try {
      // An artist excluded everywhere (0.10, decision 0083), or Discover's own left out (an artist, an album).
      if (it.subject.startsWith(EVERYWHERE)) await includeArtist(it.subject.slice(EVERYWHERE.length)).then(() => loadExcludedArtists(true));
      else await takeBackExcluded(it.subject.startsWith('excluded-artist:') ? { artist: it.subject.slice('excluded-artist:'.length) } : { key: it.subject.slice('excluded:'.length) });
      globalSearch.again++;
    } catch (e) {
      toast.fail(e, 'Could not take it back');
    }
  }

  // A result's own menu (decision 0058): a track's, an album's, an artist's, a crate's, a genre's or another word's, a
  // playlist's; the rest (a page, Settings' parts, an album not in the library, Beyond's) have none.
  type Menu =
    | { kind: 'track'; track: import('./TrackMenu.svelte').MenuTrack }
    | { kind: 'album'; source: string; id: string; title: string; artist: string | null }
    | { kind: 'artist'; source: string; name: string; id: string | null; cover: string | null }
    | { kind: 'label'; id: string }
    | { kind: 'subject'; subject: string };
  let menu = $state<Menu | null>(null);
  /** The menu as opened, kept while it closes: a tap there closes it and goes on reading what it was opened on (lib/DownloadsPanel). */
  let opened: Menu | null = null;
  const shownMenu = $derived((opened = menu ?? opened));
  function menuOf(it: SearchResult & { track?: string }): Menu | null {
    const album = /^album:([^/]+)\/(.+)$/.exec(it.subject);
    // A track's artist, album and length as the server gives them apart from its line (0.12).
    if (it.kind === 'track' && it.track && album) {
      return {
        kind: 'track',
        track: { source: album[1], id: it.track, name: it.title, artist: it.artist ?? null, album: it.album ?? null, album_id: it.album_id ?? album[2], duration_secs: it.duration_secs ?? null },
      };
    }
    if (it.kind === 'album' && album) return { kind: 'album', source: album[1], id: album[2], title: it.title, artist: (it.sub ?? '').split(' · ')[0] || null };
    const artist = /^artist:([^/]+)\/(.+)$/.exec(it.subject);
    // Cratarr's own artist by their id (LVA.2's row), named and pictured as their entry has them; another by the name it was found by.
    if (it.kind === 'artist' && artist) {
      const row = rowOf(it);
      return row.id ? { kind: 'artist', source: artist[1], name: row.name, id: row.id, cover: row.cover } : { kind: 'artist', source: artist[1], name: artist[2], id: null, cover: it.cover ?? null };
    }
    // A label by its id (LBL.2): its sheet, from search's place.
    if (labelOfRow(it)) return { kind: 'label', id: labelOfRow(it)! };
    if (it.subject.startsWith('crate:')) return { kind: 'subject', subject: it.subject };
    if (it.subject.startsWith('playlist:')) return { kind: 'subject', subject: it.subject.slice('playlist:'.length) };
    return null;
  }
  const press = (it: SearchResult & { track?: string }) => fromAction(longpress, () => () => (menu = menuOf(it)));

  /** Show all's end in sight: its next page. */
  function nearEnd(more: () => void) {
    return (el: Element) => {
      const io = new IntersectionObserver((es) => es.some((e) => e.isIntersecting) && more(), { rootMargin: '400px' });
      io.observe(el);
      return () => io.disconnect();
    };
  }
  /** One of Beyond's artists opened (W10): their page, by their id where Cratarr has them, else by their MusicBrainz id. */
  const openBeyondArtist = (x: BeyondArtist) =>
    openArtistPage(artistOpen({ id: x.artist, mbid: x.mbid, name: x.name })).catch((e) => toast.fail(e, "Their page couldn't be opened"));
  /** Out of reach: Beyond can't be asked, so its one line in Beyond's place (Find more music's before 0.19's fold). The device's
   *  index of Cratarr's records answers for Cratarr, its nothing said as before the fold (global search kept when it finds
   *  nothing, 0.19's changes). */
  const away = $derived(reach.away);
  /** Nothing in Cratarr for the words: only Beyond, if anything (then shown whole under the line). */
  const nothingHere = $derived(asked && !shownGroups.some((g) => g.kind !== 'beyond'));
</script>

{#snippet found(it: Found)}
  {@const has = menuOf(it) !== null}
  <!-- Its line; a record's card standing for several editions says how many (F12). -->
  {@const line = withEditions(it.sub, it.editions)}
  <!-- An artist's row from their one entry where the server gives their id (LVA.2's row): a rename or a picture picked shows here. -->
  {@const row = it.kind === 'artist' ? rowOf(it) : null}
  <li>
    {#if it.kind === 'work'}{@render work(it)}{:else}
    <Row size="large" title={it.kind === 'artist' ? artistLabel(row!.name, row!.number, artistNames) : it.title} label={`Open ${row?.name ?? it.title}`} onclick={() => open(it)} attach={has ? press(it) : undefined}>
      {#snippet front()}{#if it.kind !== 'setting' && !it.kind.startsWith('page:')}<span class="art" class:round={it.kind === 'artist'}><Cover src={row ? row.cover : (it.cover ?? null)} artist={it.kind === 'artist'} /><CoverStatus mark={it.request} small />{#if finding === it.subject}<CoverBusy small />{/if}</span>{/if}{/snippet}
      {#snippet badges()}{#each dotsOfResult(it) as dot (dot.id)}<i class="dot" style:background={dot.colour} role="img" aria-label={dot.name}></i>{/each}{/snippet}
      {#snippet sub()}{line}{#if it.composers?.length}<span class="why">{line ? ' · ' : ''}{it.composers.map((c) => c.name).join(', ')}</span>{/if}{#if it.known?.length}<span class="why">{line ? ' · ' : ''}{it.known.join(' · ')}</span>{:else if matchLine(it.matched, it.kind)}<span class="why">{line ? ' · ' : ''}{matchLine(it.matched, it.kind)}</span>{/if}{/snippet}
      {#snippet action()}{#if has}<button class="icon" aria-label={`Menu of ${it.title}`} title="More" onclick={() => (menu = menuOf(it))}><Icon name="moreVert" size={22} /></button>{/if}{/snippet}
    </Row>
    {/if}
  </li>
{/snippet}

<!-- Beyond (decision 0076; Find more music's since 0.19's fold): a few, its heading opening it in place; whole, its artists
     first (the library's marked), then all its records, more as it scrolls, a failed page said with Try again. -->
{#snippet beyondPart(g: FoundGroup)}
  <SectionHead title={`${g.label} (${g.total.toLocaleString()})`} onmore={g.whole ? undefined : openBeyond} />
  <ul class="rows" data-beyond>
    {#if g.whole}
      {@const artists = globalSearch.beyond?.q === q ? globalSearch.beyond.artists : []}
      {#each artists as x (x.mbid)}
        <li>
          <Row size="large" title={artistLabel(x.name, x.number, artists.map((a) => a.name))} label={`Open ${x.name}`} onclick={() => openBeyondArtist(x)}>
            {#snippet front()}<span class="art round"><Cover src={null} artist /></span>{/snippet}
            {#snippet sub()}{x.disambiguation ?? ''}{#if x.have}<span class="have">{x.disambiguation ? ' · ' : ''}in your library</span>{/if}{/snippet}
          </Row>
        </li>
      {/each}
    {/if}
    {#each g.items as it (it.subject + (it.track ?? ''))}{@render found(it)}{/each}
    {#if g.whole && globalSearch.beyond && !globalSearch.beyond.done && !globalSearch.beyondFailed}<li class="more" {@attach nearEnd(moreBeyond)}></li>{/if}
  </ul>
  {#if g.whole && globalSearch.beyondFailed}<Notice text={globalSearch.beyondFailed} onretry={beyondAgain} away="Search needs Cratarr." />{/if}
  <!-- Discogs' data shown with its attribution (its terms; 0076). -->
  {#if globalSearch.beyond?.albums.some((a) => a.sources.includes('discogs'))}
    <p class="credit">Data from <a href="https://www.discogs.com" target="_blank" rel="noopener noreferrer">Discogs</a></p>
  {/if}
{/snippet}

<!-- A work found (0.12): its composers as its second line, then its catalogue and recordings; a tap opens it, a
     long-press, a right-click or ⋮ its menu (lib/WorkMenu). -->
{#snippet work(it: SearchResult)}
  <Row size="large" title={it.title} label={`Open ${it.title}`} onclick={() => open(it)} attach={fromAction(longpress, () => () => (workMenu = workOf(it)))}>
    {#snippet front()}<span class="art"><Cover src={it.cover ?? null} /></span>{/snippet}
    {#snippet sub()}{(it.composers ?? []).map((c) => c.name).join(', ')}{#if it.sub}<span class="why">{it.composers?.length ? ' · ' : ''}{it.sub}</span>{/if}{/snippet}
    {#snippet action()}<button class="tool" aria-label="{it.title}: its menu" onclick={() => (workMenu = workOf(it))}><Icon name="moreVert" size={22} /></button>{/snippet}
  </Row>
{/snippet}

{#if q && globalSearch.all}
  <!-- Show all (decision 0076): one kind whole, more as it scrolls; back returns to every group. -->
  {@const kind = globalSearch.all}
  {@const all = globalSearch.allFound}
  {@const label = groups.find((g) => g.kind === kind)?.label ?? ''}
  <section class="global" aria-label={label}>
    <SectionHead title={all ? `${label} (${all.total.toLocaleString()})` : label} onback={() => history.back()} />
    <ul class="rows">
      {#each all?.items ?? [] as it (it.subject + (it.track ?? ''))}{@render found(it)}{/each}
      {#if all && !all.done}<li class="more" {@attach nearEnd(() => loadAll(all.q, all.kind))}></li>{/if}
    </ul>
  </section>
{:else if q && (shownGroups.length || asked || failed)}
  <section class="global" aria-label="Everywhere">
    {#if failed}<Notice text={failed} onretry={searchAgain} away="Search needs Cratarr." />{/if}
    {#if quickOn()}
      <SearchCrateCard {q} />
    {/if}
    {#if nothingHere}
      <div class="none"><p>Nothing in Cratarr for “{q}”.</p></div>
    {/if}
    {#each shownGroups as g (g.kind)}
      {#if g.kind === 'beyond'}{@render beyondPart(g)}{:else}
        <!-- Its heading opens it whole (decision 0076: every group's results, shown all). -->
        <SectionHead title={`${g.label} (${g.total.toLocaleString()})`} onmore={() => showAll(g.kind)} />
        <ul class="rows">
          {#each g.items as it (it.subject + (it.track ?? ''))}{@render found(it)}{/each}
        </ul>
      {/if}
    {/each}
    {#if away}<Notice text="" away="Find more music needs Cratarr." />{/if}
  </section>
{:else if q}
  <!-- Nothing yet, the server's answer for these words not in: the wait, not "nothing" (lib/search listShows). -->
  <Asking now={kept.loader} room="page" />
{/if}
{#if menu?.kind === 'track'}
  <TrackMenu track={menu.track} onclose={() => (menu = null)} />
{:else if menu?.kind === 'album'}
  {@const m = shownMenu as Extract<Menu, { kind: 'album' }>}
  {#if opensRecord(m.source)}<RecordMenu id={m.id} from="search" title={m.title} credit={m.artist} onclose={() => (menu = null)} />
  {:else}<AlbumMenu source={m.source} album={{ id: m.id, title: m.title, artist: m.artist }} onclose={() => (menu = null)} />{/if}
{:else if menu?.kind === 'artist'}
  <ArtistRowMenu source={menu.source} name={menu.name} id={menu.id} cover={menu.cover} onclose={() => (menu = null)} />
{:else if menu?.kind === 'label'}
  {@const m = shownMenu as Extract<Menu, { kind: 'label' }>}
  <LabelSheet id={m.id} from="search" onclose={() => (menu = null)} />
{:else if menu?.kind === 'subject'}
  <SubjectMenu subject={menu.subject} onclose={() => (menu = null)} />
{/if}
{#if leftOut}
  {@const it = leftOut}
  <MenuSheet label={it.title} title={it.title} item={{ title: it.title }} images={it.cover ? [it.cover] : []} chips={[it.sub ?? '']} onclose={() => (leftOut = null)}>
    <MenuEntry icon="undo" label="Take back" onclick={() => takeBack(it)} />
  </MenuSheet>
{/if}
<!-- A server that cannot search (before 0.9.3) or did not answer: nothing more than the page's own. -->

{#if workMenu}{@const w = workMenu}<WorkMenu mbid={w.mbid} title={w.title} onopen={() => (workOpen = w)} onclose={() => (workMenu = null)} />{/if}
{#if workOpen}<WorkSheet mbid={workOpen.mbid} title={workOpen.title} onclose={() => (workOpen = null)} />{/if}

<style>
  /* The pages' own side gutter (the owner: too little room on the left), outside any page's <main>. */
  .global {
    margin-top: 4px;
    padding: 0 clamp(12px, 2vw, 32px);
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* A work's ⋮ (0.12), as WorkSheet's. */
  .tool {
    display: grid;
    place-items: center;
    width: 40px;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }

  .art {
    position: relative;
    display: block;
    width: 48px;
    height: 48px;
    overflow: hidden;
    border-radius: 6px;
  }

  .art.round {
    border-radius: 50%;
  }

  /* A result's ⋮ (its menu), as a list row's. */
  .icon {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }

  /* A library's dot, as the Library's lists have it. */
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .why {
    color: var(--accent-ink);
  }

  .credit {
    margin: 0 0 8px 16px;
    color: var(--muted);
    font-size: 11px;
  }

  .credit a {
    color: inherit;
  }

  .none {
    display: grid;
    justify-items: center;
    gap: 12px;
    padding: 24px 16px;
    color: var(--muted);
    text-align: center;
  }

  .none p {
    margin: 0;
  }

  /* One of Beyond's artists the library has, as Find more music marked them. */
  .have {
    color: var(--accent-ink);
  }

</style>
