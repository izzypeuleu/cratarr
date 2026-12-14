<script lang="ts">
  // A record's artist by hand (SCENARIOS-DC3 MATCH.11, MATCH.12), an administrator's, from the record's artist chip: "Split into
  // artists" (the parts proposed at "&", each editable and resolved before Confirm by the picker's names: the one artist of its
  // name, a namesake picked by hand, else a new artist; never for a "feat." credit) or "Change artist" (the picker's suggestions,
  // alike names first, or a new artist by the words typed). Each with the other records credited the same way offered, each
  // ticked (`GET /api/artists/{id}/offer`, never a search). One command on the one path, said with its Undo; Reset gives the
  // record back its sources' credit where it is the hand's (lib/handCredit holds the decisions, pure; the bodies and answers are
  // the server's generated types). As lib/CrateMenu's steps.
  import { untrack } from 'svelte';
  import { artistOffer, artistPicker, changeArtist, resetRecordArtists, splitArtist, type Answer } from './api';
  import Asking from './Asking.svelte';
  import { artists, artistsOf, recordOf, records, recordsOf } from './cache.svelte';
  import type { HandCredited } from './generated/HandCredited';
  import { changeBody, confirmable, handWords, partResolution, pickerRows, proposedParts, splitBody, type Part } from './handCredit';
  import type { ActionView } from './generated/ActionView';
  import type { IconName } from './Icon.svelte';
  import { plural } from './insights.svelte';
  import MenuEntry from './MenuEntry.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import { ICON_OF } from './menuTable';
  import { toast } from './toast.svelte';
  import { withUndo } from './undo.svelte';

  let {
    record,
    artist,
    credit,
    start = null,
    onclose,
  }: { record: string; artist: string; credit: string; start?: 'split' | 'change' | null; onclose: () => void } = $props();

  let step = $state<'menu' | 'split' | 'change'>('menu');
  let working = $state(false);
  const recordShown = recordOf(() => ({ id: record, place: { from: 'library' } }));
  /** What the record's entity offers on this artist (MATCH.11, MATCH.12; CN13: the server decides who may, and that a "feat."
   *  credit is never split): Split into artists, Change artist, and Reset artists where the credit is the hand's. */
  const OFFERS = ['split_artist', 'change_artist', 'reset_artists'];
  const acts = $derived(recordShown.shown?.entity?.actions ?? []);
  const offers = (name: string) => acts.find((a) => a.name === name && (a.fields?.artist ?? null) === (name === 'reset_artists' ? null : artist)) ?? null;
  // Nothing offered this viewer: no sheet.
  $effect(() => {
    if (recordShown.shown?.entity && step === 'menu' && !OFFERS.some((n) => offers(n))) onclose();
  });

  // The other records credited the same way, each ticked (MATCH.11's "offer the rest", MATCH.12's offer).
  let offer = $state<string[]>([]);
  let ticked = $state<Record<string, boolean>>({});
  let offerRead = $state(false);
  const offered = recordsOf(() => offer);
  function readOffer() {
    artistOffer(artist, record).then(
      (o) => {
        offer = o.records;
        ticked = Object.fromEntries(o.records.map((r) => [r, true]));
        offerRead = true;
      },
      (e) => {
        offerRead = true;
        toast.fail(e, "The other records couldn't be read");
      },
    );
  }
  const also = () => offer.filter((r) => ticked[r]);

  // Split: each part as given, resolved by the picker's names.
  let parts = $state<(Part & { choose?: string[] })[]>([]);
  const namesakes = artistsOf(() => parts.flatMap((p) => p.choose ?? []));
  async function resolve(i: number) {
    const given = parts[i]?.name ?? '';
    const name = given.trim();
    if (!name) return;
    try {
      const r = partResolution(name, (await artistPicker(artist, name)).artists);
      if (parts[i]?.name !== given) return;
      parts[i] = 'artist' in r ? { name: given, artist: r.artist } : 'choose' in r ? { name: given, artist: null, choose: r.choose } : { name: given, artist: null, new: true };
    } catch (e) {
      toast.fail(e, "The artists couldn't be read");
    }
  }
  function startSplit() {
    parts = proposedParts(credit).map((name) => ({ name, artist: null }));
    parts.forEach((_, i) => void resolve(i));
    readOffer();
    step = 'split';
  }

  // Change: the picker's suggestions for the words typed, or a new artist by them.
  let q = $state('');
  let picks = $state<{ id: string; name: string; alike: boolean }[]>([]);
  let to = $state<{ artist: string } | { name: string } | null>(null);
  function find() {
    const now = q.trim();
    artistPicker(artist, now).then(
      (p) => q.trim() === now && (picks = pickerRows(p, artist)),
      (e) => toast.fail(e, "The artists couldn't be read"),
    );
  }
  function startChange() {
    readOffer();
    find();
    step = 'change';
  }

  function done(how: 'split' | 'change' | 'reset', { result, undo, rev }: Answer<HandCredited>) {
    for (const r of result.records) records.after(r, rev);
    for (const a of new Set([artist, ...result.artists])) artists.after(a, rev);
    withUndo(handWords(how), [undo], { after: () => result.records.forEach((r) => records.refused(r)) });
    onclose();
  }
  async function confirm(how: 'split' | 'change') {
    if (working) return;
    working = true;
    try {
      done(how, how === 'split' ? await splitArtist(artist, splitBody(record, parts, also())) : await changeArtist(artist, changeBody(record, to!, also())));
    } catch (e) {
      toast.fail(e, how === 'split' ? "It wasn't split" : "The artist wasn't changed");
    } finally {
      working = false;
    }
  }
  async function reset() {
    if (working) return;
    working = true;
    try {
      done('reset', await resetRecordArtists(record));
    } catch (e) {
      toast.fail(e, "It wasn't reset");
    } finally {
      working = false;
    }
  }
  // Opened from the record sheet's entry: its step at once (read once, as it opens).
  untrack(() => {
    if (start === 'split') startSplit();
    else if (start === 'change') startChange();
  });
</script>

{#snippet entry(a: ActionView | null, go: () => void)}
  {#if a}<MenuEntry icon={a.icon as IconName} label={a.title} onclick={go} />{/if}
{/snippet}

{#snippet offerRows()}
  {#if !offerRead}
    <Asking />
  {:else if offer.length}
    <p class="line">{`Also on the other ${plural(offer.length, 'record')} credited '${credit}'`}</p>
    {#each offer as r (r)}<MenuEntry icon={ICON_OF.album} label={offered.of(r)?.entity?.properties.title.value ?? r} switched={!!ticked[r]} onclick={() => (ticked[r] = !ticked[r])} />{/each}
  {/if}
{/snippet}

<MenuSheet label={credit} title={credit} {onclose} onback={step === 'menu' ? null : () => (step = 'menu')} {step}>
  {#if step === 'split'}
    {#each parts as p, i (i)}
      <div class="step field"><input type="text" aria-label={`Part ${i + 1}`} bind:value={parts[i].name} onchange={() => void resolve(i)} /></div>
      {#if p.choose}
        {#each p.choose as id (id)}<MenuEntry icon={ICON_OF.artist} label={namesakes.of(id)?.entity?.properties?.title ?? p.name} switched={p.artist === id} onclick={() => (parts[i] = { ...p, artist: id, new: false })} />{/each}
        <MenuEntry icon={ICON_OF.addTo} label="A new artist" switched={!!p.new} onclick={() => (parts[i] = { ...p, artist: null, new: true })} />
      {:else if p.new}
        <p class="line">A new artist</p>
      {/if}
    {/each}
    {@render offerRows()}
    <MenuEntry icon="check" label="Confirm" disabled={working || !confirmable(parts)} onclick={() => void confirm('split')} />
  {:else if step === 'change'}
    <div class="step field"><input type="search" placeholder="Find an artist" aria-label="Find an artist" bind:value={q} oninput={find} /></div>
    {#each picks as p (p.id)}<MenuEntry icon={ICON_OF.artist} label={p.name} switched={!!to && 'artist' in to && to.artist === p.id} onclick={() => (to = { artist: p.id })} />{/each}
    {#if q.trim() && !picks.some((p) => p.name.toLowerCase() === q.trim().toLowerCase())}
      <MenuEntry icon={ICON_OF.addTo} label={`A new artist: ${q.trim()}`} switched={!!to && 'name' in to} onclick={() => (to = { name: q })} />
    {/if}
    {@render offerRows()}
    <MenuEntry icon="check" label="Confirm" disabled={working || !to} onclick={() => void confirm('change')} />
  {:else}
    {@render entry(offers('split_artist'), startSplit)}
    {@render entry(offers('change_artist'), startChange)}
    {@render entry(offers('reset_artists'), reset)}
  {/if}
</MenuSheet>

<style>
  .step {
    padding: 0 16px 8px;
  }

  .field {
    display: grid;
  }

  /* Record Edit's field (lib/RecordEdit, lib/CrateMenu). */
  input {
    min-height: 36px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: 15px;
  }

  .line {
    margin: 0;
    padding: 4px 16px 8px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
