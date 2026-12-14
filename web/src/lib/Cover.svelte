<script module lang="ts">
  // Covers that failed to load (an album without art answers 404, as does Android's /__device/cover for an album it
  // has none for): every place that shows one shows the stand-in at once, without asking again. Blurred backdrops
  // check it too, and leave themselves out. Only that 404 is kept: one that failed for another reason is asked again after
  // a pause, and those that failed while Cratarr was out of reach when it is back (lib/coverFailures).
  import { answered, failures } from './coverFailures.svelte';
  const misses = failures();
  const failed = misses.failed;
  export const coverBroken = (src: string | null | undefined) => !src || !!failed[src];
  /** `why`: what it answered, where known; left out, the browser is asked. */
  export const coverBroke = (src: string | null | undefined, why?: number | null) => {
    if (src) misses.note(src, why);
  };
  /** A mosaic's covers as drawn: four while four of them load, else one (the first that loads, or the stand-in), so
   *  failed covers never make a grid of stand-ins. */
  export function mosaicOf(srcs: string[]): string[] {
    const ok = srcs.filter((s) => !coverBroken(s));
    return !srcs.length ? [] : ok.length >= 4 ? ok.slice(0, 4) : [ok[0] ?? srcs[0]];
  }

  // Every cover's box, by one observer: a list draws hundreds. Its longer side in device pixels, as laid out and as it changes.
  const told = new WeakMap<Element, (px: number) => void>();
  let boxes: ResizeObserver | null = null;
  function watchBox(node: HTMLElement, tell: (px: number) => void) {
    boxes ??= new ResizeObserver((all) => {
      for (const e of all) told.get(e.target)?.(Math.max(e.contentRect.width, e.contentRect.height) * (window.devicePixelRatio || 1));
    });
    told.set(node, tell);
    boxes.observe(node);
    return () => {
      boxes?.unobserve(node);
      told.delete(node);
    };
  }
</script>

<script lang="ts">
  // A cover, or the stand-in where there is none (no address, or the image fails to load): our record mark, faint (the
  // text colour at 28 %, 45 % of the tile), on a tile a step lighter than the page (--tile). The owner's pick, stand-in
  // A (2026-10-19: "if they don't exist, we need a better way to show up than a broken component"), one look
  // everywhere. It fills its box and takes the box's corners, so the place that draws it sizes and rounds the box. A
  // place on another ground (the visuals' sheets) sets --cover-tile and --cover-mark.
  import Mark from './Mark.svelte';
  import Icon from './Icon.svelte';
  import { ICON_OF } from './menuTable';
  import { coverAsk, sizable } from './coverSize';

  /** `onready`: its picture in (or failed, its stand-in shown). `whole`: the whole picture, whatever its box: the player's and a
   *  panel's own (finding 86). */
  let {
    src,
    lazy = true,
    whole = false,
    onfail,
    onready,
    artist = false,
  }: {
    src: string | null | undefined;
    lazy?: boolean;
    whole?: boolean;
    onfail?: (src: string) => void;
    onready?: () => void;
    /** An artist's picture (PIC.2): its stand-in is the artist's mark, never a record's. */
    artist?: boolean;
  } = $props();

  // A list's cover is asked at about the size its box shows (lib/coverSize), so nothing is asked before the box is laid out. The
  // size only grows: a cover in is never asked again smaller.
  let box = $state(0);
  const sized = $derived(!!src && !whole && sizable(src));
  // What it draws (lib/coverSize coverAsk): a list's cover at its size, asked even where its whole picture failed elsewhere.
  const choice = $derived(coverAsk(src, whole, box, failed));
  const asked = $derived('ask' in choice ? choice.ask : null);
  const measure = (node: HTMLElement) => watchBox(node, (px) => px > box && (box = px));

  function fail(e: Event) {
    const at = (e.currentTarget as HTMLImageElement).getAttribute('src');
    if (!at) return;
    // As the place that draws it knows it: a record with no cover has none at any size. What the asked size answered says
    // which (lib/coverFailures).
    const why = answered(at);
    if (src) coverBroke(src, why);
    coverBroke(at, why);
    onfail?.(src ?? at);
    onready?.();
  }
</script>

{#if asked}
  <!-- A new image for each address (0.18.4): a reused image element keeps its old picture until the new one loads, so one page showed the
       last record's cover under the next one's title for as long as its own took (21 s, 2026-12-02). -->
  {#key asked}<img
    class="cover"
    src={asked}
    alt=""
    loading={lazy ? 'lazy' : 'eager'}
    decoding="async"
    draggable="false"
    onerror={fail}
    onload={() => onready?.()}
    {@attach sized ? measure : undefined}
  />{/key}
{:else if 'measure' in choice}
  <!-- Its box, measured before anything is asked. -->
  <span class="cover" aria-hidden="true" {@attach measure}></span>
{:else}
  <!-- Its stand-in is ready at once: one known to fail, or none to load (a flow shows it then, the owner 2026-10-26). -->
  <span class="cover standin" aria-hidden="true" {@attach () => onready?.()}>{#if artist}<Icon name={ICON_OF.artist} />{:else}<Mark fill="currentColor" />{/if}</span>
{/if}

<style>
  .cover {
    display: block;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    border-radius: inherit;
    object-fit: cover;
  }

  .standin {
    display: grid;
    place-items: center;
    background: var(--cover-tile, var(--tile));
    color: var(--cover-mark, color-mix(in srgb, var(--text) 28%, transparent));
  }

  .standin :global(svg) {
    width: 45%;
    height: 45%;
  }
</style>
