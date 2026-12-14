<script lang="ts">
  // A menu's Discover group for something on Bandcamp (decision 0071, the owner 2026-10-25: "the Discover buttons need
  // their own section or group"): Want (or Requested), and Not interested where it is a suggestion, as lib/bandcampWant reads
  // them, the one source its page's action row reads too (the owner, 2026-12-07). The player's track menu and a Bandcamp album's.
  import { hrefOf } from './addresses';
  import { bandcampWant } from './bandcampWant.svelte';
  import MenuEntry from './MenuEntry.svelte';
  import MenuGroup from './MenuGroup.svelte';

  let {
    page,
    artist = null,
    album = null,
    onclose,
  }: {
    page: string | null;
    /** Its names where its album's own can't be read (Bandcamp switched off or holding): a track's menu gives none. */
    artist?: string | null;
    album?: string | null;
    onclose: () => void;
  } = $props();
  const w = bandcampWant(() => ({ page, artist, album }));
  /** The menu closes, then the action runs. */
  const closing = (run: () => Promise<void>) => () => {
    onclose();
    void run();
  };
  const suggestion = $derived(w.suggestion);
  const other = $derived(w.other);
  const want = closing(w.want);
  const wantOther = closing(w.wantOther);
  const no = closing(w.no);
</script>

<MenuGroup label="Discover">
  {#if suggestion}
    {#if suggestion.asked}
      <MenuEntry
        icon="inbox"
        label="Requested"
        onclick={() => {
          onclose();
          location.hash = hrefOf('requests');
        }}
      />
    {:else}
      <MenuEntry icon="circlePlus" label="Want" disabled={!suggestion.may} onclick={want} />
    {/if}
    <MenuEntry icon="thumbsDown" label="Not interested" onclick={no} />
  {:else if other}
    {#if other.asked}
      <MenuEntry
        icon="inbox"
        label="Requested"
        onclick={() => {
          onclose();
          location.hash = hrefOf('requests');
        }}
      />
    {:else}
      <MenuEntry icon="circlePlus" label="Want" disabled={!other.may} onclick={wantOther} />
    {/if}
  {/if}
</MenuGroup>
