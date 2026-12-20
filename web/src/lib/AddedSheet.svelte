<script lang="ts">
  // What a Play does with the tracks added by hand still to come, asked (lib/addedAsk): App's, one for every Play.
  // "Always do this" first, as a dialog's "don't ask again" comes before its buttons; Settings' Player part changes it
  // later (SCENARIOS-PB PB.9).
  import MenuEntry from './MenuEntry.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import { addedAsk } from './addedAsk.svelte';

  let always = $state(false);
</script>

{#if addedAsk.value}
  {@const a = addedAsk.value}
  <MenuSheet
    label="Tracks you added"
    icon="listChecks"
    title={a.count === 1 ? 'Keep the track you added?' : `Keep the ${a.count} tracks you added?`}
    chips={['A new queue plays']}
    onclose={() => ((addedAsk.value = null), (always = false))}
  >
    <MenuEntry icon="pin" label="Always do this" switched={always} onclick={() => (always = !always)} />
    <MenuEntry icon="listChecks" label="Keep them" onclick={() => (a.choose(true, always), (always = false))} />
    <MenuEntry icon="clearQueue" label="Clear them" onclick={() => (a.choose(false, always), (always = false))} />
  </MenuSheet>
{/if}
