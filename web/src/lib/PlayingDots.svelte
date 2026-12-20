<script lang="ts">
  // What plays, its one sign (the owner, 2026-10-27: "only one playing indicator"): dots moving up and down in a wave,
  // a wave of brightness running through them with it; still while paused. In the text's colour (what holds it sets
  // it). A list's playing track has it in place of its number, a track's cover and an album's Play over theirs.
  // The wave steps on the page's one beat, four times a second (lib/dotBeat, 0.19.9): never a CSS wave the compositor
  // redraws every frame.
  import { beat, joinBeat } from './dotBeat.svelte';
  import { dotLevel } from './dotWave';

  let { still = false, count = 4, small = false }: { still?: boolean; count?: number; small?: boolean } = $props();

  $effect(() => (still ? undefined : joinBeat()));
</script>

<span class="dots" class:still class:small aria-hidden="true"
  >{#each { length: count } as _, i (i)}<i class={still ? undefined : `l${dotLevel(beat.phase, i)}`}></i>{/each}</span
>

<style>
  .dots {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .dots i {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: currentColor;
  }

  .small {
    gap: 2px;
  }

  .small i {
    width: 3px;
    height: 3px;
  }

  /* The wave's steps: low and dim, half, high and bright. */
  .dots i.l0 {
    opacity: 0.35;
  }

  .dots i.l1 {
    opacity: 0.675;
    transform: translateY(-1.5px);
  }

  .dots i.l2 {
    transform: translateY(-3px);
  }

  @media (prefers-reduced-motion: reduce) {
    .dots i.l0,
    .dots i.l1,
    .dots i.l2 {
      opacity: 1;
      transform: none;
    }
  }

  /* Animations off on this device (Display): the same as the system's reduced motion. */
  :global(:root[data-motion='off']) .dots i.l0,
  :global(:root[data-motion='off']) .dots i.l1,
  :global(:root[data-motion='off']) .dots i.l2 {
    opacity: 1;
    transform: none;
  }
</style>
