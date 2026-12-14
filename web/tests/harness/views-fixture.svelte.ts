// A shown playlist's three views as lib/PlaylistView and lib/SuggestedTracks set them up (SCENARIOS-0181.8, 0181.9), each effect
// counting the asks it would make: the playlist found in the shell's playlists by its id, its values through `shownValues`, the
// profile's list from its id, the suggestions given its count. The views' own source is checked to set them up so (the test).
import { shownValues } from '../../src/lib/viewAsks.svelte';
import type { Playlist } from '../../src/lib/api';

/** The shell's playlists, as a pushed state or a read from the device replaces them whole (lib/live's `take`, `refresh`). */
export const live = $state({ playlists: [] as Playlist[] });

/** The asks each view made. */
export const asks = { rows: 0, profile: 0, suggestions: 0 };

/** The playlist `id` shown: its views set up. */
export function show(id: string) {
  return $effect.root(() => {
    const p = $derived(live.playlists.find((x) => x.id === id) ?? null);
    const shown = shownValues(() => p);
    const profileList = $derived(shown.id ? { list: { kind: 'playlist', id: shown.id } } : null);
    $effect(() => {
      void shown.count;
      void shown.dead;
      asks.rows++;
    });
    $effect(() => {
      void profileList;
      asks.profile++;
    });
    // SuggestedTracks, given `count={shown.count}`: its effect reads the prop.
    const suggestions = { get count() {
      return shown.count;
    } };
    $effect(() => {
      void suggestions.count;
      asks.suggestions++;
    });
  });
}
