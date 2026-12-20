<script lang="ts">
  // The View sheet's card editor (APP-2, its 0.18.12 cut; the owner, 2026-12-03 and 2026-12-07): at Advanced, the Library's row or
  // tile as a live card, one record of the list drawn as the shelf draws it (lib/CardChip), its places drop targets: beside the title,
  // after the artist, each line, a new line above, between or below them, and the cover's five zones (its corners and its middle, one
  // chip each: #9); under it the tray, whose chips are hidden.
  // A chip dropped where it may not go goes back (lib/cardLayout's fits). The row and the tile each keep their own card, each with
  // Reset to default. On svelte-dnd-action (the owner's go, 2026-12-04): pointer, touch and keyboard alike.
  import { flip } from 'svelte/animate';
  import { dndzone, type DndEvent } from 'svelte-dnd-action';
  import { library } from './albums.svelte';
  import type { ListedAlbum } from './api';
  import CardChip from './CardChip.svelte';
  import Icon from './Icon.svelte';
  import { CHIP_NAMES, SPOTS, cardOf, tray, withZone, type CardLayout, type ChipId, type Spot, type Zone } from './cardLayout';
  import { dotsOf } from './copiesRule';
  import { shownIn } from './sources.svelte';
  import { prefs } from './prefs.svelte';

  let { layout }: { layout: CardLayout } = $props();

  const FLIP_MS = 150;
  /** One chip in a zone, as the drag knows it. */
  type Held = { id: string; isDndShadowItem?: boolean };

  const card = $derived(cardOf(prefs.albumCards[layout], layout));
  const SAMPLE: ListedAlbum = {
    id: 'al-0',
    title: 'Record title',
    artist: 'Artist',
    year: 1999,
    added: null,
    path: null,
    tracks: 10,
    format: 'FLAC',
    bitrate_kbps: null,
    tags: ['Genre'],
    duration_secs: 2520,
    type: 'Album',
  };
  /** The record the card shows: the list's first, else one made up to show every chip. */
  const shown = $derived.by(() => {
    const s = library.view?.sources.find((x) => x.albums.length);
    return s ? { source: s.id, a: s.albums[0], dots: dotsOf(s.albums[0], s.library_info, shownIn(s.id)) } : { source: 'cratarr', a: SAMPLE, dots: [] };
  });

  /** Each zone's chips while one is dragged over it (svelte-dnd-action's consider); none: the card's own. */
  let dragging = $state<Record<string, Held[]>>({});
  const keyOf = (z: Zone) => (typeof z === 'string' ? z : 'line' in z ? `line:${z.line}` : 'cover' in z ? `cover:${z.cover}` : `new:${z.newLine}`);
  const held = (ids: readonly ChipId[]): Held[] => ids.map((id) => ({ id }));
  function itemsOf(z: Zone): Held[] {
    const mine = dragging[keyOf(z)];
    if (mine) return mine;
    if (z === 'tray') return held(tray(card));
    if (z === 'title' || z === 'artist') return held(card[z]);
    if ('line' in z) return held(card.lines[z.line] ?? []);
    if ('cover' in z) return held(card.cover[z.cover] ? [card.cover[z.cover]!] : []);
    return [];
  }
  const consider = (z: Zone) => (e: CustomEvent<DndEvent<Held>>) => (dragging[keyOf(z)] = e.detail.items);
  // A drop ends in two zones, the one it left and the one it went to, in either order: the one it went to (whose list holds it)
  // places it (lib/cardLayout's withZone takes it from where it was, or leaves it there where it may not go); the other only
  // ends the drag.
  function finalize(z: Zone) {
    return (e: CustomEvent<DndEvent<Held>>) => {
      const ids = e.detail.items.filter((x) => !x.isDndShadowItem).map((x) => x.id);
      dragging = {};
      if (ids.includes(e.detail.info.id)) prefs.albumCards[layout] = withZone(card, layout, z, ids);
    };
  }
  const zone = (z: Zone) => ({ items: itemsOf(z), flipDurationMs: FLIP_MS, type: 'card-chip' });
  const SPOT_NAMES: Record<Spot, string> = {
    upperLeft: 'Upper left corner',
    upperRight: 'Upper right corner',
    lowerLeft: 'Lower left corner',
    lowerRight: 'Lower right corner',
    middle: 'The middle',
  };
  /** A zone's name, a corner's saying so while the middle holds one (kept, not drawn on the cover). */
  const spotName = (spot: Spot) => (spot !== 'middle' && card.cover.middle ? `${SPOT_NAMES[spot]}, not shown while the middle holds one` : SPOT_NAMES[spot]);
  function reset() {
    delete prefs.albumCards[layout];
    dragging = {};
  }
</script>

{#snippet chips(z: Zone, place: 'title' | 'artist' | 'line', label: string)}
  <span class="zone" role="group" class:empty={!itemsOf(z).length} aria-label={label} use:dndzone={zone(z)} onconsider={consider(z)} onfinalize={finalize(z)}>
    {#each itemsOf(z) as x (x.id)}
      <span class="pill" title={CHIP_NAMES[x.id as ChipId]} animate:flip={{ duration: FLIP_MS }}>
        <small>{CHIP_NAMES[x.id as ChipId]}</small>
        <CardChip id={x.id as ChipId} source={shown.source} a={shown.a} {place} dots={shown.dots} />
      </span>
    {/each}
  </span>
{/snippet}

<div class="editor" role="group" aria-label="The {layout === 'grid' ? 'tile' : 'row'}'s card">
  <div class="card" class:grid={layout === 'grid'}>
    <div class="cover" role="group" aria-label="On the cover">
      {#each SPOTS as spot (spot)}
        <span
          class="zone spot"
          class:empty={!itemsOf({ cover: spot }).length}
          class:inactive={spot !== 'middle' && !!card.cover.middle}
          data-at={spot}
          role="group"
          aria-label={spotName(spot)}
          title={spotName(spot)}
          use:dndzone={zone({ cover: spot })}
          onconsider={consider({ cover: spot })}
          onfinalize={finalize({ cover: spot })}
        >
          {#each itemsOf({ cover: spot }) as x (x.id)}
            <span class="pill round" title={CHIP_NAMES[x.id as ChipId]} aria-label={CHIP_NAMES[x.id as ChipId]} animate:flip={{ duration: FLIP_MS }}
              ><Icon name={x.id === 'play' ? 'play' : 'heart'} size={14} /></span
            >
          {/each}
        </span>
      {/each}
    </div>
    <div class="text">
      <div class="title"><strong>{shown.a.title}</strong>{@render chips('title', 'title', 'Beside the title')}</div>
      <div class="artist">{shown.a.artist ?? 'Unknown artist'}{@render chips('artist', 'artist', 'After the artist')}</div>
      {#each card.lines as _, i (i)}
        {@render chips({ newLine: i }, 'line', 'A new line here')}
        {@render chips({ line: i }, 'line', `Line ${i + 1}`)}
      {/each}
      {@render chips({ newLine: card.lines.length }, 'line', 'A new line here')}
    </div>
  </div>
  <p class="note">Hidden: drag a chip onto the card to show it, or here to hide it.</p>
  <div class="tray">{@render chips('tray', 'line', 'Hidden')}</div>
  <button class="reset" disabled={prefs.albumCards[layout] === undefined} onclick={reset}>Reset to default</button>
</div>

<style>
  .editor {
    display: grid;
    gap: 8px;
    padding: 8px 0;
  }
  .card {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 10px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .card.grid {
    grid-template-columns: 1fr;
  }
  .text {
    display: grid;
    gap: 4px;
    min-width: 0;
  }
  .title,
  .artist {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .artist {
    color: var(--muted);
  }
  .zone {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    min-width: 48px;
    border-radius: 8px;
  }
  .zone.empty {
    border: 1px dashed var(--border);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 28px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface, transparent);
    cursor: grab;
    font-size: 0.8rem;
  }
  .pill small {
    color: var(--muted);
  }
  /* The cover's five zones (#9), laid out as they sit on it: its corners and its middle, one chip each. */
  .cover {
    display: grid;
    grid-template: repeat(3, 34px) / repeat(3, 34px);
    gap: 4px;
    align-self: start;
    justify-self: start;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  .spot {
    justify-content: center;
    min-width: 0;
    min-height: 0;
  }
  .spot[data-at='upperLeft'] {
    grid-area: 1 / 1;
  }
  .spot[data-at='upperRight'] {
    grid-area: 1 / 3;
  }
  .spot[data-at='lowerLeft'] {
    grid-area: 3 / 1;
  }
  .spot[data-at='lowerRight'] {
    grid-area: 3 / 3;
  }
  .spot[data-at='middle'] {
    grid-area: 2 / 2;
  }
  /* A corner while the middle holds one: what it holds kept, not drawn on the cover. */
  .spot.inactive {
    opacity: 0.4;
  }
  .pill.round {
    justify-content: center;
    width: 28px;
    padding: 0;
    border-radius: 50%;
    color: var(--accent-ink);
  }
  .pill.round :global(svg) {
    fill: currentColor;
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .tray .zone {
    min-height: 40px;
    padding: 6px;
  }
  .reset {
    justify-self: start;
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .reset:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
