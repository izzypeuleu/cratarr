<script lang="ts">
  // The one cover wait (the owner, 2026-10-27; 2026-12-07: one place, its ring drawn only while it shows): a cover whose album
  // or crate is being opened, or the player's cover waiting for a new one (lib/NowPlaying), when that takes long. After
  // LOADER_AFTER_MS (lib/loader, the one rule: what is there stays, then the sign) it dims, with everything on it, and the ring
  // turns over it; it goes the moment the cover no longer waits, so a new cover shows at once at full brightness (the owner,
  // 2026-10-26). Only a cover asked for, never a cover's picture loading (the owner: not many signs at once). Whether it waits
  // is the caller's to say. Over the cover, inside its positioned box: it dims the cover's buttons too, but never blocks them;
  // every tap goes through (the owner, 2026-12-07: a play is blocked only where it is impossible, and a cover waiting never
  // makes it so; an impossible play is its control's own business).
  import ProgressRing from './ProgressRing.svelte';
  import { LOADER_AFTER_MS } from './loader';

  let { waiting, size = 40 }: { waiting: boolean; size?: number } = $props();

  let slow = $state(false);
  $effect(() => {
    if (!waiting) return void (slow = false);
    const t = setTimeout(() => (slow = true), LOADER_AFTER_MS);
    return () => clearTimeout(t);
  });
  const on = $derived(waiting && slow);
</script>

<span class="cover-wait" class:on aria-hidden="true">{#if on}<ProgressRing progress={null} {size} spin />{/if}</span>

<style>
  .cover-wait {
    position: absolute;
    inset: 0;
    z-index: 2;
    border-radius: inherit;
    background: rgb(0 0 0 / 0.7);
    opacity: 0;
    pointer-events: none;
    transition: opacity 400ms ease-out;
  }

  .cover-wait.on {
    opacity: 1;
  }
</style>
