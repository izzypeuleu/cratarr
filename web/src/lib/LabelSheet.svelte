<script lang="ts">
  // A label's sheet as a place opens it (SCENARIOS-DC3 LBL.2, LBL.6, LBL.7, LBL.8; TP13's page half): its one entity read from that
  // place (`from`: its own page, search, a record's About) through the one label cache, drawn by lib/LabelMenu where the server's
  // answer offers each row, and what each does (lib/labelActions, pure): its records played as a collection of their own
  // (`Collection::Label`), a radio within the label, its records' tracks added to a playlist, the viewer's heart by its id, Out
  // everywhere and Take back on the one path with their Undo. The page decides no right.
  import { favoriteLabel } from './api';
  import { linkTo } from './addresses';
  import { labelEntityOf, labels } from './cache.svelte';
  import { setLabelOut } from './excludedLabels.svelte';
  import { labelActionOf, labelCollection } from './labelActions';
  import LabelMenu from './LabelMenu.svelte';
  import { labelCovers } from './labelPage';
  import { leavePlayer } from './navStep.svelte';
  import { viewOver } from './panel.svelte';
  import { pickOf, playCollection } from './play.svelte';
  import { collectionIn } from './within';
  import { openRadio } from './radioAsk.svelte';
  import { share } from './share';
  import { toast } from './toast.svelte';
  import { TracksToPlaylist } from './tracksToPlaylist.svelte';

  let { id, from, onclose }: { id: string; from: string; onclose: () => void } = $props();

  const shown = labelEntityOf(() => ({ id, place: { from } }));
  const e = $derived(shown.shown?.entity ?? null);
  const title = $derived(e?.properties?.title ?? '');

  /** A label's records' tracks, as the server picks them in order (read when Add to playlist is asked). */
  const tracksOf = async () => (await pickOf(labelCollection(id), 'play', 'cratarr')).tracks.map((t) => t.id);
  let ids = $state<string[]>([]);
  const toList = new TracksToPlaylist(
    () => 'cratarr',
    () => ids,
    // svelte-ignore state_referenced_locally
    `the records of ${title}`,
  );

  async function onaction(a: { name: string }) {
    const does = labelActionOf(a.name, !!e?.properties?.favorite);
    if (!does) return;
    try {
      if ('play' in does) await playCollection(labelCollection(id), does.play, title);
      else if ('radio' in does) openRadio({ name: title, kind: 'label', within: collectionIn(labelCollection(id)), seed: async () => (await tracksOf()).slice(0, 300) });
      else if ('playlist' in does) ids = await tracksOf();
      else if ('heart' in does) {
        await favoriteLabel(id, does.heart);
        labels.after(id);
      } else await setLabelOut(id, title, does.out);
    } catch (err) {
      labels.refused(id);
      toast.fail(err, "It couldn't be done");
    }
  }

  function onlink(l: { name: string; href: string }) {
    if (/^https?:\/\//.test(l.href)) return void window.open(l.href, '_blank', 'noopener');
    if (l.name === 'share') return void share(title, title, linkTo('library', l.href));
    leavePlayer();
    if (l.name === 'go_label') return void viewOver(l.href);
  }
</script>

{#if e}
  <LabelMenu {title} picture={labelCovers(e)[0] ?? null} actions={e.actions} links={e.links} favorite={!!e.properties?.favorite} {toList} {onaction} {onlink} {onclose} />
{/if}
