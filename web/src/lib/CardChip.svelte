<script lang="ts">
  // One chip of a record's card (APP-2, lib/cardLayout), as the Library's row and tile draw it and as the View sheet's editor shows it,
  // one drawing for both. `place`: beside the title, after the artist, or on a line of its own (each with today's look). A chip with
  // nothing to say for this record draws nothing. The play button is the shelf's own (it plays), drawn there on the cover.
  import type { ListedAlbum } from './api';
  import type { ChipId } from './cardLayout';
  import type { Dot } from './copiesRule';
  import { addedOn, quality, useOf, weak } from './albums.svelte';
  import { isFavorite } from './favourites.svelte';
  import { clockText } from './remote.svelte';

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
</script>

{#if id === 'dots'}
  {#each dots as dot (dot.id)}<i class="dot" style:background={dot.colour} role="img" aria-label={dot.name}></i>{/each}
{:else if id === 'year'}
  {#if a.year}<span class:released={place !== 'line'}>{a.year}</span>{/if}
{:else if id === 'playing'}
  {#if here}<span class="now">{place === 'artist' ? ' · playing' : 'playing'}</span>{/if}
{:else if id === 'heart'}
  {#if isFavorite(source, a.id)}<span class="heart" role="img" aria-label="Favourite">♥</span>{/if}
{:else if id === 'tracks'}
  <span>{a.tracks} {a.tracks === 1 ? 'track' : 'tracks'}</span>
{:else if id === 'quality'}
  <span class:weak={weak(a)}>{quality(a)}</span>
{:else if id === 'added'}
  {#if used}<span>{used}</span>{:else if a.added}<span>added {addedOn(a.added)}</span>{/if}
{:else if id === 'genres'}
  {#each a.tags as t (t)}<span class="tag">{t}</span>{/each}
{:else if id === 'length'}
  {#if a.duration_secs}<span>{clockText(a.duration_secs)}</span>{/if}
{:else if id === 'type'}
  {#if a.type}<span>{a.type}</span>{/if}
{:else if id === 'plays'}
  {#if use?.plays}<span>{use.plays === 1 ? '1 play' : `${use.plays} plays`}</span>{/if}
{:else if id === 'lastPlayed'}
  {#if use?.played}<span>played {addedOn(use.played)}</span>{/if}
{:else if id === 'rating'}
  {#if use?.rating}<span>{'★'.repeat(use.rating)}</span>{/if}
{/if}

<style>
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .released {
    color: var(--muted);
    font-weight: 400;
  }
  .now {
    color: var(--accent-ink);
    font-weight: 600;
  }
  .heart {
    color: var(--accent-ink);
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
