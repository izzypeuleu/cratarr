<script lang="ts">
  // Cratarr's loading sign: the mark in motion (lib/markMotion.ts, the owner's tuning). It opens with the Reveal, plays
  // loop variations while `loading`, and once that is false ends with the Vanish after the playing variation, then
  // calls `ondone`. Reduced motion: the still mark. `size` is its diameter. It moves only where it can be seen, and not
  // `moving` (a crate's foot while no page of it is read), it rests after the variation playing (lib/markMotion's
  // markClock: 0.19.2, a long crate's foot out of sight drew it every frame).
  import { reducedMotion } from './motion';
  import { untrack } from 'svelte';
  import { CENTRE, LINE_EDGE_IN, LINE_EDGE_OUT, NOTHING, WHOLE, markClock, type Paths } from './markMotion';

  let { size = 48, loading = true, moving = true, ondone }: { size?: number; loading?: boolean; moving?: boolean; ondone?: () => void } = $props();

  // The system's reduced motion, or Animations off on this device (lib/motion).
  const reduced = typeof matchMedia !== 'undefined' && reducedMotion();
  let frame = $state<Paths>(reduced ? WHOLE : NOTHING);
  // The lines show only between two edges (one per mark on the page, so the mask's id is its own).
  const edge = `mark-edge-${Math.random().toString(36).slice(2)}`;

  let svg = $state<SVGSVGElement>();
  /** Its motion while it is here (none with reduced motion); told what changes without starting it again. */
  let clock: ReturnType<typeof markClock> | null = null;
  $effect(() => {
    const el = svg;
    if (reduced || !el) return;
    const c = (clock = markClock(
      (p) => (frame = p),
      () => untrack(() => ondone?.()),
      { request: (tick) => requestAnimationFrame(tick), cancel: (id) => cancelAnimationFrame(id) },
    ));
    untrack(() => {
      c.move(moving);
      if (!loading) c.still();
    });
    // Seen: on the screen, not scrolled out of sight in what holds it (everywhere, where there is no observer).
    const sight = typeof IntersectionObserver === 'undefined' ? null : new IntersectionObserver((es) => c.seen(es[es.length - 1].isIntersecting));
    if (sight) sight.observe(el);
    else c.seen(true);
    return () => {
      sight?.disconnect();
      c.stop();
      clock = null;
    };
  });
  $effect(() => {
    const m = moving;
    untrack(() => clock?.move(m));
  });
  $effect(() => {
    if (loading) return;
    if (reduced) ondone?.();
    else untrack(() => clock?.still());
  });
</script>

<svg bind:this={svg} class="loader" width={size} height={size} viewBox="30 30 48 48" role="img" aria-label="Loading">
  <defs>
    <mask id={edge}>
      <circle cx={CENTRE.x} cy={CENTRE.y} r={LINE_EDGE_OUT} fill="#fff" />
      <circle cx={CENTRE.x} cy={CENTRE.y} r={LINE_EDGE_IN} fill="#000" />
    </mask>
  </defs>
  {#each frame.rings as d, i (i)}<path {d} fill-rule="evenodd" />{/each}
  <g mask="url(#{edge})">
    {#each frame.lines as [d, o], i (i)}<path {d} opacity={o} />{/each}
  </g>
</svg>

<style>
  .loader {
    display: block;
    fill: var(--accent);
  }
</style>
