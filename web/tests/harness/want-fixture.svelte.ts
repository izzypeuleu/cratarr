// Two views of one Bandcamp album's Want, as the page shows them at once (the owner, 2026-12-11, on the tablet): its sheet's
// Discover group (lib/DiscoverEntries) and its page's action row (lib/PlaylistView), each asking lib/bandcampWant.
import { bandcampWant, type WantAbout } from '../../src/lib/bandcampWant.svelte';
/** The live channel as the page hears it (lib/events): what Cratarr says changed. */
export { emit } from '../../src/lib/events.svelte';

/** The sheet and the row of `about`, set up as the two components set them up. */
export function shown(about: WantAbout) {
  let sheet!: ReturnType<typeof bandcampWant>;
  let row!: ReturnType<typeof bandcampWant>;
  const stop = $effect.root(() => {
    sheet = bandcampWant(() => about);
    row = bandcampWant(() => about);
  });
  return { sheet, row, stop };
}
