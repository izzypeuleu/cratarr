<script lang="ts">
  // A menu's entries as the table has them (decision 0058, lib/menuTable): its kind's cards in order, each entry
  // drawn by the menu's own `entry` (which shows it or not, as what is true of the object says); a card left with
  // nothing in it is not shown (lib/MenuGroup). Discover's card and a selection's extra draw their own cards.
  // `children`: what goes with the entries unseen (a file picker). Out of reach, only what works without Cratarr shows (decision
  // 0085), and one line says the rest needs it: a sheet drawn from its entity by the server's `away` marks (`marks`, SCENARIOS-DC1b
  // TK12), one the device draws itself by lib/menuTable's DEVICE_AWAY.
  import type { Snippet } from 'svelte';
  import MenuCards from './MenuCards.svelte';
  import MenuGroup from './MenuGroup.svelte';
  import { cardsOf, offeredAway, offeredTo, OWN_CARD, type EntryId, type MenuKind } from './menuTable';
  import { me } from './me.svelte';
  import { reach } from './reach.svelte';

  // `lead`: a card of the menu's own before the table's (a record not had's Want, F36).
  let {
    kind,
    entry,
    lead,
    children,
    marks,
  }: {
    kind: MenuKind;
    entry: Snippet<[EntryId]>;
    lead?: Snippet;
    children?: Snippet;
    /** Whether the entity the sheet is drawn from marks entry `e` as working away; none: a sheet the device draws itself. */
    marks?: (e: EntryId) => boolean;
  } = $props();
  // What the viewer may: Download… and Sync only with "Offline" (RI3).
  const shown = (entries: readonly EntryId[]) => entries.filter((e) => offeredAway(e, reach.away, marks) && offeredTo(e, me.permissions));
</script>

<MenuCards>
  {@render lead?.()}
  {#each cardsOf(kind) as card (card.group)}
    {#if card.entries.every((e) => OWN_CARD.includes(e))}
      {#each shown(card.entries) as e (e)}{@render entry(e)}{/each}
    {:else}
      <MenuGroup label={card.label}>{#each shown(card.entries) as e (e)}{@render entry(e)}{/each}</MenuGroup>
    {/if}
  {/each}
  {@render children?.()}
  {#if reach.away}<p class="away">The rest needs Cratarr.</p>{/if}
</MenuCards>

<style>
  .away {
    margin: 4px 16px 8px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
