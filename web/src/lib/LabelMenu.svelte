<script lang="ts">
  // A label's sheet (SCENARIOS-DC3 LBL.2, OQ-DC3-2 (b); DC3b.2): the artist sheet's rows and pattern (MenuSheet, the table's cards,
  // lib/menuTable's `label` kind), every row drawn only where the server's answer offers it: its `actions`, from decide() (Play,
  // Shuffle, Add to queue, Start radio, Add to playlist, Favourite, Out everywhere or Take back), and its `links` (Go to label where it
  // is opened from elsewhere, Share, Web search). The page decides no right: a row the answer leaves out is not drawn. What each
  // does is its opener's (`onaction`, `onlink`): the label's page plays its records, the radio stays within the label
  // (`Within::Label`), Out everywhere and Take back are commands on the one path with their Undo.
  import MenuEntry from './MenuEntry.svelte';
  import MenuTable from './MenuTable.svelte';
  import MenuSheet, { type SheetAction } from './MenuSheet.svelte';
  import { ICON_OF, inOrder, type EntryId } from './menuTable';
  import type { IconName } from './Icon.svelte';
  import PlaylistsStep from './PlaylistsStep.svelte';
  import type { TracksToPlaylist, ToPlaylistStep } from './tracksToPlaylist.svelte';

  /** One action the server offers (its `ActionView`): its name, words, icon, and its address. */
  type Offered = { name: string; title: string; icon: string; method: string; href: string; fields?: unknown };
  /** One place the sheet goes (its `Link`). */
  type Went = { name: string; title: string; icon: string; href: string };

  let {
    title,
    picture = null,
    actions,
    links,
    favorite = false,
    toList = null,
    onaction,
    onlink,
    onclose,
  }: {
    /** The label's title as the view heads it (its number only where a namesake shows, LBL.5). */
    title: string;
    /** Its one picture's first cover, none: the stand-in. */
    picture?: string | null;
    actions: Offered[];
    links: Went[];
    /** The viewer's heart, as the answer says it. */
    favorite?: boolean;
    /** Add to playlist's step (lib/tracksToPlaylist): the label's records' tracks, as its opener reads them. */
    toList?: TracksToPlaylist | null;
    onaction: (a: Offered) => void;
    onlink: (l: Went) => void;
    onclose: () => void;
  } = $props();

  /** The server's offer of `name`, where it makes one. */
  const offers = (name: string) => actions.find((a) => a.name === name);
  const goes = (name: string) => links.find((l) => l.name === name);
  const out = $derived(offers('out_everywhere') ?? offers('take_back'));

  const LARGE: [string, string, IconName][] = [
    ['play', 'Play', 'play'],
    ['shuffle', 'Shuffle', 'shuffle'],
    ['add_to_queue', 'Add to queue', 'listAdd'],
    ['start_radio', 'Start radio', 'radio'],
  ];
  const large = $derived.by<SheetAction[]>(() =>
    inOrder(
      'label',
      LARGE.flatMap(([name, label, icon]) => {
        const a = offers(name);
        return a ? [{ icon, label, onclick: () => act(a) }] : [];
      }),
    ),
  );

  function act(a: Offered) {
    onaction(a);
    onclose();
  }
  /** Add to playlist: its opener reads the label's tracks, the playlists' step shows here (as an artist's sheet's). */
  let step = $state<ToPlaylistStep>('menu');
  function toPlaylist(a: Offered) {
    onaction(a);
    if (toList) step = 'lists';
    else onclose();
  }

  function go(l: Went) {
    onlink(l);
    onclose();
  }
</script>

{#snippet entry(e: EntryId)}
  {#if e === 'goLabel'}
    {@const l = goes('go_label')}
    {#if l}<MenuEntry icon={ICON_OF.label} label={l.title} onclick={() => go(l)} />{/if}
  {:else if e === 'favourite'}
    {@const a = offers('favourite')}
    {#if a}<MenuEntry icon="heart" label="Favourite" switched={favorite} onclick={() => onaction(a)} />{/if}
  {:else if e === 'excludeLabel'}
    {#if out}<MenuEntry icon="ban" label={out.title} switched={out.name === 'take_back'} onclick={() => act(out)} />{/if}
  {:else if e === 'addToPlaylist'}
    {@const a = offers('add_to_playlist')}
    {#if a}<MenuEntry icon="playlists" label="Add to playlist" onclick={() => toPlaylist(a)} />{/if}
  {:else if e === 'share'}
    {@const l = goes('share')}
    {#if l}<MenuEntry icon="share" label="Share" onclick={() => go(l)} />{/if}
  {:else if e === 'webSearch'}
    {@const l = goes('web_search')}
    {#if l}<MenuEntry icon="search" label="Web search" onclick={() => go(l)} />{/if}
  {/if}
{/snippet}

<MenuSheet
  label={title}
  {onclose}
  images={picture ? [picture] : []}
  {title}
  item={{ title }}
  actions={large}
  onback={step === 'menu' ? null : () => (step = step === 'again' ? 'lists' : 'menu')}
  {step}
>
  {#if step === 'menu' || !toList}
    <!-- The shared groups, in the table's order (decision 0058, lib/menuTable). -->
    <MenuTable kind="label" {entry} />
  {:else}
    <PlaylistsStep to={toList} bind:step {onclose} />
  {/if}
</MenuSheet>
