<script lang="ts" module>
  /** A use by the icon of the page that shows it (Collection shows Music, Incoming its own), so a chip needs no second word; the
   *  word is still there for screen readers. */
  export const USE_ICON = { main: 'library', incoming: 'incoming', own: 'user' } as const;
  export const USE_WORD = { main: 'Main library', incoming: 'Incoming', own: 'Own music', unused: 'Not used' } as const;
</script>

<script lang="ts">
  // A library as a switch chip (decision 0034, as Symfonium's library chips): its use's icon and its name, on as the chips are,
  // off only outlined; the last one on cannot be switched off. The one chip of the libraries' control: the switch's on the
  // Filter sheet and a crate's own rows in its editor (SCENARIOS-DC1b CU20.1: the same component and words).
  import Icon from './Icon.svelte';

  let { name, use, on, last = false, onturn }: { name: string; use: 'main' | 'incoming' | 'own'; on: boolean; last?: boolean; onturn: (on: boolean) => void } = $props();
</script>

<button class="lib" class:off={!on} aria-pressed={on} disabled={last} aria-label={`${name}, ${USE_WORD[use]}`} onclick={() => onturn(!on)}
  ><Icon name={USE_ICON[use]} size={16} /><span>{name}</span></button
>

<style>
  /* Above a card's own tap area (the Filter sheet's .pick::after), which covers the whole card. */
  .lib {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 0 12px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: color-mix(in srgb, var(--art-accent, var(--accent)) 18%, transparent);
    color: inherit;
    font: inherit;
    font-size: 0.9rem;
    cursor: pointer;
  }

  .lib.off {
    border-color: var(--border);
    background: none;
    color: var(--muted);
  }

  .lib:disabled {
    cursor: default;
  }
</style>
