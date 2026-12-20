<script lang="ts">
  // Player (the owner, 2026-10-25: Display's concerns apart): the player's row of extra details (shown or not, and which
  // facts in what order: lib/settings/DetailsGroup), what a Play does with tracks added by hand (the account's, SCENARIOS-PB
  // PB.9), the gestures and the full-screen player's bands (lib/BandControls).
  import BandControls from '../BandControls.svelte';
  import { COVER_TOUCHES, prefs, SWIPES_DEFAULT, SWIPES_DOWN, SWIPES_SIDE, SWIPES_UP, type PlayerSwipes } from '../prefs.svelte';
  import ChoiceSheet from './ChoiceSheet.svelte';
  import Group from './Group.svelte';
  import Item from './Item.svelte';
  import DetailsGroup from './DetailsGroup.svelte';
  import { offerReset } from './reset.svelte';
  import { ADDED_ON_PLAY, playerItems, QUEUE } from './resetItems.svelte';

  // What Reset puts back: the part's declaration (lib/settings/resetItems), its bands' looks with it (they disagreed:
  // the owner, 2026-11-02).
  offerReset('player', playerItems);
  const SWIPE_ROWS: { key: keyof PlayerSwipes; name: string; options: { value: string; label: string }[] }[] = [
    { key: 'upLeft', name: 'Swipe up, left', options: SWIPES_UP },
    { key: 'upRight', name: 'Swipe up, right', options: SWIPES_UP },
    { key: 'downLeft', name: 'Swipe down, left', options: SWIPES_DOWN },
    { key: 'downRight', name: 'Swipe down, right', options: SWIPES_DOWN },
    { key: 'left', name: 'Swipe left', options: SWIPES_SIDE },
    { key: 'right', name: 'Swipe right', options: SWIPES_SIDE },
    { key: 'tap', name: 'Tap', options: COVER_TOUCHES },
    { key: 'doubleTap', name: 'Double tap', options: COVER_TOUCHES },
    { key: 'circle', name: 'Circle', options: COVER_TOUCHES },
  ];
  let choosing = $state<(typeof SWIPE_ROWS)[number] | null>(null);
  /** What a Play does with tracks added by hand still to come (SCENARIOS-PB PB.9). */
  const ADDED_CHOICES: { value: 'ask' | 'keep' | 'clear'; label: string; line: string }[] = [
    { value: 'ask', label: 'Ask each time', line: 'A sheet asks whether to keep or clear them' },
    { value: 'keep', label: 'Keep them', line: "Play next's after the first track played, Add to queue's after the rest" },
    { value: 'clear', label: 'Clear them', line: 'The new queue holds only what was played' },
  ];
  let choosingAdded = $state(false);
</script>

<DetailsGroup />

<!-- A Play over tracks added by hand still to come (Play next's, Add to queue's): Ask shows a sheet with Keep, Clear and
     "Always do this", which sets this; Keep or Clear does so at once. The account's, on each of its devices. -->
<Group title={QUEUE} more="A Play makes a new queue. The tracks you added by hand and have not heard yet can go along, or not.">
  <Item name={ADDED_ON_PLAY} value={ADDED_CHOICES.find((c) => c.value === prefs.addedOnPlay)?.label ?? null} onclick={() => (choosingAdded = true)} />
</Group>
{#if choosingAdded}
  <ChoiceSheet
    title={ADDED_ON_PLAY}
    options={ADDED_CHOICES}
    value={prefs.addedOnPlay}
    onchange={(v) => (prefs.addedOnPlay = v)}
    onclose={() => (choosingAdded = false)}
  />
{/if}

<!-- The player's swipes (the owner, 2026-10-26): up and down, on its left half and its right, each its choice. -->
<Group
  title="Gestures"
  more="Swipes up and down anywhere on the player, apart for its left and its right half; left and right, a tap, a double tap and a circle on the cover."
>
  {#each SWIPE_ROWS as r (r.key)}
    <Item name={r.name} value={r.options.find((o) => o.value === prefs.playerSwipes[r.key])?.label ?? null} onclick={() => (choosing = r)} />
  {/each}
</Group>
{#if choosing}
  {@const r = choosing}
  <ChoiceSheet
    title={r.name}
    options={r.options}
    value={prefs.playerSwipes[r.key]}
    onchange={(v) => (prefs.playerSwipes = { ...prefs.playerSwipes, [r.key]: v })}
    onclose={() => (choosing = null)}
  />
{/if}

<!-- The full-screen player's bands (lib/BandGlass): the same settings as the player's own sheet (lib/BandControls), as
     rows here, each slider in its sheet (the owner, 2026-10-25: as Settings' other sliders). -->
<Group title="Visualisation">
  <BandControls rows />
</Group>
