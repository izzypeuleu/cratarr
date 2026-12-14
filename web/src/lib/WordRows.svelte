<script module lang="ts">
  // A page's words: one labelled row per kind, its heading by its count (Genre, Genres), each word a chip opening its crate
  // (`crate:<kind>:<word>`), held for its menu. Every page's header draws them here, compact; About draws the same rows as its
  // own facts' chips, with this tap and hold (lib/wordRows).
  import { longpress } from './longpress';
  import { viewOver } from './panel.svelte';
  import { CRATE } from './crates.svelte';
  import type { WordRow } from './wordRows';

  /** A word's subject: its crate, what a tap opens and a hold's menu is of. */
  export const wordSubject = (row: WordRow, w: string) => `${CRATE}${row.kind}:${w}`;
  /** A word tapped: its crate, over the page. */
  export const openWord = (row: WordRow, w: string) => viewOver(wordSubject(row, w));
</script>

<script lang="ts">
  let { rows, onhold }: { rows: readonly WordRow[]; onhold?: (subject: string, row: WordRow) => void } = $props();
</script>

{#each rows as row (row.kind)}<p class="words"><span class="row-head">{row.label}</span>{#each row.words as w (w)}<button onclick={() => openWord(row, w)} use:longpress={() => onhold?.(wordSubject(row, w), row)}>{w}</button>{/each}</p>{/each}

<style>
  p.words {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin: 0;
  }

  .row-head {
    margin-right: 4px;
    color: var(--muted);
    font-size: 12px;
  }

  button {
    flex: none;
    padding: 1px 8px;
    border: 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--text) 10%, transparent);
    color: inherit;
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
</style>
