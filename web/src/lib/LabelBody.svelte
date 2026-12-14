<script lang="ts">
  // A label's page (W11, C56; lib/labelPage), its one entity (SCENARIOS-DC3 D1, LBL.1) as the panel reads it through the one label
  // cache: what the house has apart from what it hasn't, as an artist's page (F10): "In your library" at once, never moved by the
  // lists' reading; "Not in your library" the section's loader while they are read, then their records, or why there are none in
  // F1's words. Each with its cover, title and line (credit, year, catalogue number, its type), a request's mark on its cover; a tap
  // opens its record, made one at open and tied to this label (lib/openRecord). Shown, the label is opened (`POST /api/labels/open
  // { label }`, RLB.4): its lists read by its job where due; what that reads reaches the page as the label told changed (LVA.1),
  // never asked again by the page (LVA.4). The next hundred of each source's list is read as the list's end comes into view (OQ10
  // (a), `{ label, more }`). As search's Beyond rows.
  import { setContext } from 'svelte';
  import { openLabel } from './api';
  import { openNotHad } from './albums.svelte';
  import { rowKey } from './missingRows';
  import { labels } from './cache.svelte';
  import Cover from './Cover.svelte';
  import CoverBusy from './CoverBusy.svelte';
  import CoverStatus from './CoverStatus.svelte';
  import { sendsOpen } from './entityOpen';
  import type { LabelEntity } from './generated/LabelEntity';
  import { HOLD } from './holdPlace.svelte';
  import { fromDiscogs, labelLists, labelRead, labelRows, moreToRead, rowLine, rowOpenable, type LabelRow } from './labelPage';
  import PageLoading from './PageLoading.svelte';
  import { matchesSearch, searchNone } from './pageView.svelte';
  import { sectionPlace } from './recordPage';
  import Row from './Row.svelte';
  import SectionHead from './SectionHead.svelte';
  import FilterSheet from './FilterSheet.svelte';
  import { LABEL_HAD, LABEL_NOT_HAD } from './filterKinds';
  import { filtersOn, passing } from './listFilter.svelte';
  import { toast } from './toast.svelte';

  let {
    entity,
    searching = false,
  }: {
    /** The label as its one entity answers it (the generated type), kept current by the one cache. */
    entity: LabelEntity;
    /** The panel's own search is on: only the records that have the words, nothing read on. */
    searching?: boolean;
  } = $props();

  /** While the panel's own search is on, only the records that have the words. */
  const keep = (r: LabelRow) => !searching || matchesSearch(r.title, r.credit, r.catno);
  const lists = $derived(labelLists(entity));
  // A funnel per list (0.19.2, the owner 2026-12-07: a panel with several lists has a funnel per list, each its own conditions and
  // count): each list judged by the server (`{ kind: 'label', id, had }`), its rows keyed as it keys them.
  const hadPass = passing(() => LABEL_HAD, () => ({ list: { kind: 'label', id: entity.id, had: true } }));
  const notHadPass = passing(() => LABEL_NOT_HAD, () => ({ list: { kind: 'label', id: entity.id, had: false } }));
  const passes = (p: { keys: Set<string> | null }) => (r: LabelRow) => !p.keys || p.keys.has(rowKey(r));
  const had = $derived(lists.had.filter(keep).filter(passes(hadPass)));
  const notHad = $derived(lists.not_had.filter(keep).filter(passes(notHadPass)));
  /** The list whose Filter sheet is open. */
  let filtering = $state<typeof LABEL_HAD | typeof LABEL_NOT_HAD | null>(null);
  const counted = $derived(
    filtering === LABEL_HAD
      ? { shown: had.length, total: lists.had.length, pending: hadPass.pending }
      : { shown: notHad.length, total: lists.not_had.length, pending: notHadPass.pending },
  );
  // The page's words leave none of it: said from the magnifier (decision 0095).
  searchNone(() => searching && !had.length && !notHad.length && { n: labelRows(entity).length, one: 'record' }, 'panel');
  /** What Not in your library shows (F10): its records; while the lists are read, the loader naming what it reads; once read,
   *  why there are none. While the panel's search is on, its hits alone. */
  /** A list its filter leaves empty: said, its funnel kept in sight to change it. */
  const FILTERED = { line: 'None of these pass the filter.' };
  const notHadPlace = $derived(
    searching ? (notHad.length ? 'rows' : null) : filtersOn(LABEL_NOT_HAD) && lists.not_had.length && !notHad.length ? FILTERED : sectionPlace(labelRead(entity), notHad.length),
  );
  // Not in your library's read never holds the panel (lib/holdPlace): In your library shows at once (F10).
  setContext(HOLD, undefined);

  /** The label's open, once per opening (RLB.4, LK.D6), by any account but a key that only reads (offered nothing that changes
   *  anything, lib/entityOpen): read again once it is begun, its job's reading then said. */
  let opened = '';
  $effect(() => {
    if (opened === entity.id || !sendsOpen(entity.actions)) return;
    const id = (opened = entity.id);
    openLabel(entity.id).then(
      () => labels.after(id),
      () => {},
    );
  });

  /** The next hundred of each source whose list reads on, one after another (`{ label, more }`); a source that fails waits for the
   *  next look. */
  let reading = false;
  async function readOn() {
    const e = entity;
    if (reading || searching || !moreToRead(e).length) return;
    reading = true;
    try {
      for (const source of moreToRead(e)) await openLabel(e.id, source);
      labels.after(e.id);
    } catch {
      /* the server says why on its next answer */
    } finally {
      reading = false;
    }
  }
  function nearEnd(el: Element) {
    const io = new IntersectionObserver((es) => es.some((e) => e.isIntersecting) && void readOn(), { rootMargin: '400px' });
    io.observe(el);
    return () => io.disconnect();
  }

  /** The row being opened (its section and place): its record made first where none holds it yet. */
  let opening = $state<string | null>(null);
  async function open(r: LabelRow, key: string) {
    if (opening !== null) return;
    opening = key;
    try {
      await openNotHad(rowOpenable(r), entity.id);
    } catch (e) {
      toast.fail(e, "It couldn't be opened");
    } finally {
      opening = null;
    }
  }
</script>

{#snippet row(r: LabelRow, key: string)}
  <li>
    <Row size="large" title={r.title} label={`Open ${r.title}`} onclick={() => open(r, key)}>
      {#snippet front()}<span class="art"><Cover src={r.cover ?? null} /><CoverStatus mark={r.request ?? null} small />{#if opening === key}<CoverBusy small />{/if}</span>{/snippet}
      {#snippet sub()}{rowLine(r)}{/snippet}
    </Row>
  </li>
{/snippet}

<!-- What the house has, at once and apart (F10): never replaced or moved by the lists' reading. -->
{#if had.length || (lists.had.length && filtersOn(LABEL_HAD))}
  <section aria-label="In your library">
    <SectionHead title="In your library" onfilter={() => (filtering = LABEL_HAD)} filters={filtersOn(LABEL_HAD)} />
    {#if had.length}
      <ul class="rows">
        {#each had as r (rowKey(r))}{@render row(r, `had:${rowKey(r)}`)}{/each}
      </ul>
    {:else}<p class="empty">{FILTERED.line}</p>{/if}
  </section>
{/if}
{#if notHadPlace}
  <section aria-label="Not in your library">
    <SectionHead title="Not in your library" onfilter={lists.not_had.length ? () => (filtering = LABEL_NOT_HAD) : undefined} filters={filtersOn(LABEL_NOT_HAD)} />
    {#if notHadPlace === 'rows'}
      <ul class="rows">
        {#each notHad as r (rowKey(r))}{@render row(r, `not:${rowKey(r)}`)}{/each}
        <!-- The list's end: the next hundred of each source, asked again once the list has grown. -->
        {#if !searching && moreToRead(entity).length}{#key lists.not_had.length}<li class="more" {@attach nearEnd}></li>{/key}{/if}
      </ul>
    {:else if 'reading' in notHadPlace}<PageLoading><p class="opening">{notHadPlace.reading}</p></PageLoading>{:else}<p class="empty">{notHadPlace.line}</p>{/if}
  </section>
{/if}
<!-- Discogs' data shown with its attribution (its terms; 0076). -->
{#if fromDiscogs(labelRows(entity))}<p class="credit">Data from <a href="https://www.discogs.com" target="_blank" rel="noopener noreferrer">Discogs</a></p>{/if}
{#if !searching && !had.length && !notHadPlace}<p class="empty">No records.</p>{/if}
{#if filtering}<FilterSheet kind={filtering} {counted} onclose={() => (filtering = null)} />{/if}

<style>
  .rows {
    margin: 0 0 12px;
    padding: 0;
    list-style: none;
  }

  .art {
    position: relative;
    display: block;
    width: 48px;
    height: 48px;
    overflow: hidden;
    border-radius: 6px;
  }

  section {
    margin-top: 16px;
  }

  .empty {
    margin: 0 16px 12px;
    color: var(--muted);
  }

  /* What a section's loader waits for, under its mark (lib/PageLoading's own line). */
  .opening {
    margin: 0;
    color: var(--muted);
  }

  .credit {
    margin: 0 16px 12px;
    color: var(--muted);
    font-size: 11px;
  }

  .credit a {
    color: inherit;
  }
</style>
