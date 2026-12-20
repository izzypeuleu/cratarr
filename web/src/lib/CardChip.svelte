<script lang="ts">
  // One chip of a record's card (APP-2, lib/cardLayout), as the Library's row and tile draw it and as the View sheet's editor shows it,
  // one drawing for both. `place`: beside the title, after the artist, or on a line of its own (each with today's look). A chip with
  // nothing to say for this record draws nothing. The play button is the shelf's own (it plays), drawn there on the cover. After the
  // artist each chip draws " · " before it, as "playing" did (the owner, 2026-12-14: "Glass Harbour2019" read as one word).
  import type { ListedAlbum } from './api';
  import type { ChipId } from './cardLayout';
  import type { Dot } from './copiesRule';
  import { addedOn, quality, useOf, weak } from './albums.svelte';
  import { isFavorite } from './favourites.svelte';
  import { clockText } from './remote.svelte';
  import Icon from './Icon.svelte';

  let {
    id,
    source,
    a,
    place,
    dots = [],
    here = false,
    used = null,
  }: {
    id: ChipId;
    source: string;
    a: ListedAlbum;
    place: 'title' | 'artist' | 'line';
    /** Its library dots, as the shelf works them out. */
    dots?: Dot[];
    /** It plays now. */
    here?: boolean;
    /** How it was used, where the list is ordered by that (the shelf's line in place of "added"). */
    used?: string | null;
  } = $props();
  const use = $derived(id === 'plays' || id === 'lastPlayed' || id === 'rating' ? useOf(source, a.id) : null);
  /** What a chip draws before it: after the artist " · ", in the same condition as what it draws; elsewhere nothing. */
  const sep = $derived(place === 'artist' ? ' · ' : '');
</script>

{#if id === 'dots'}
  {#if dots.length}{sep}{/if}{#each dots as dot (dot.id)}<i class="dot" class:after={place === 'artist'} style:background={dot.colour} role="img" aria-label={dot.name}></i>{/each}
{:else if id === 'year'}
  {#if a.year}{sep}<span class:released={place !== 'line'}>{a.year}</span>{/if}
{:else if id === 'playing'}
  {#if here}<span class="now">{sep}playing</span>{/if}
{:else if id === 'heart'}
  {#if isFavorite(source, a.id)}{sep}<span class="heart" role="img" aria-label="Favourite"><Icon name="heart" size={16} /></span>{/if}
{:else if id === 'tracks'}
  {sep}<span>{a.tracks} {a.tracks === 1 ? 'track' : 'tracks'}</span>
{:else if id === 'quality'}
  {sep}<span class:weak={weak(a)}>{quality(a)}</span>
{:else if id === 'added'}
  {#if used}{sep}<span>{used}</span>{:else if a.added}{sep}<span>added {addedOn(a.added)}</span>{/if}
{:else if id === 'genres'}
  {#if a.tags.length}{sep}{/if}{#each a.tags as t (t)}<span class="tag">{t}</span>{/each}
{:else if id === 'length'}
  {#if a.duration_secs}{sep}<span>{clockText(a.duration_secs)}</span>{/if}
{:else if id === 'type'}
  {#if a.type}{sep}<span>{a.type}</span>{/if}
{:else if id === 'plays'}
  {#if use?.plays}{sep}<span>{use.plays === 1 ? '1 play' : `${use.plays} plays`}</span>{/if}
{:else if id === 'lastPlayed'}
  {#if use?.played}{sep}<span>played {addedOn(use.played)}</span>{/if}
{:else if id === 'rating'}
  {#if use?.rating}{sep}<span>{'★'.repeat(use.rating)}</span>{/if}
{/if}

<style>
  /* A box of its own size wherever it goes: after the artist it sits in a line of text, where an inline box takes no width or
     height (#9); beside the title and on a line of its own, in a flex row. */
  .dot {
    display: inline-block;
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    vertical-align: middle;
  }
  /* After the artist: room from the name, and from the dot before it. */
  .dot.after {
    margin-left: 5px;
  }
  .released {
    color: var(--muted);
    font-weight: 400;
  }
  .now {
    color: var(--accent-ink);
    font-weight: 600;
  }
  /* The icon set's heart, filled in the accent at the text's size, no circle (the owner, 2026-12-14). */
  .heart {
    display: inline-flex;
    align-items: center;
    color: var(--accent-ink);
    vertical-align: middle;
  }
  .heart :global(svg) {
    width: 1em;
    height: 1em;
    fill: currentColor;
  }
  .weak {
    color: var(--danger-ink);
  }
  .tag {
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 999px;
  }
</style>
