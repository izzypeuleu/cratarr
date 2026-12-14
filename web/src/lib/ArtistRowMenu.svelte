<script lang="ts">
  // An artist's menu from a list's row (a search's artist row, its long-press; the owner, 2026-10-25: as the albums'):
  // the artist panel's own menu (lib/ArtistMenu), its tracks and heart read when it opens. Cratarr's own artist by their id
  // where the row has it (W10, SCENARIOS-DC3 LVA.2's row): read, hearted, played and shared by it, so a namesake is never
  // taken for them, their heart as last heard on any device of the account.
  import { hiddenLibraries } from './listFilter.svelte';
  import { artistView, type ArtistView } from './api';
  import { artistHeartOf, keepArtistHeart, setArtistHeart } from './favourites.svelte';
  import ArtistMenu from './ArtistMenu.svelte';
  import type { LocalTrack } from './localPlayer.svelte';
  import { playCollection } from './play.svelte';
  import { toast } from './toast.svelte';

  let {
    source,
    name,
    id = null,
    cover,
    onclose,
  }: {
    source: string;
    name: string;
    /** Cratarr's own artist's id for life (W10), where the row has it: what they are read, hearted and played by. */
    id?: string | null;
    cover: string | null;
    onclose: () => void;
  } = $props();

  let view = $state<ArtistView | null>(null);
  /** Their heart as their view read it, or as set here; undefined where the server keeps no favourite artists. */
  let read = $state<boolean | undefined>(undefined);
  $effect(() => {
    artistView(source, id ?? name, hiddenLibraries()).then(
      (v) => {
        view = v;
        read = v.favorite ?? undefined;
        keepArtistHeart(source, id, v.favorite);
      },
      (e) => (toast.fail(e, "The artist couldn't be read"), onclose()),
    );
  });
  /** Their heart as last heard (LVA.2: told by the live channel, on every device of the account), else as their view read it. */
  const favorite = $derived(read === undefined ? undefined : ((id ? artistHeartOf(source, id) : undefined) ?? read));
  const tracks = $derived<LocalTrack[]>(
    (view?.rows ?? [])
      .filter((r) => r.id && !r.missing)
      .map((r) => ({ source: view!.source, id: r.id!, name: r.name ?? r.file, artist: r.artist, album: r.album, album_id: r.album_id ?? null, duration_secs: r.duration_secs })),
  );
  // Shows the change at once, back as it was when the server refuses.
  async function toggle() {
    const was = favorite;
    const on = !was;
    read = on;
    keepArtistHeart(source, id, on);
    try {
      await setArtistHeart(source, name, on, id);
    } catch (e) {
      read = was;
      keepArtistHeart(source, id, was);
      toast.fail(e, "The favourite didn't change");
    }
  }
  async function act(mode: 'play' | 'shuffle' | 'next' | 'last') {
    onclose();
    try {
      await playCollection({ kind: 'artist', source, name, ...(id ? { id } : {}) }, mode, name);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }
</script>

{#if view}
  <ArtistMenu {source} {name} id={id} {cover} albums={view.albums.length} {tracks} {favorite} ontogglefavorite={toggle} onact={act} {onclose} />
{/if}
