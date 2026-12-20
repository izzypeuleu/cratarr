// A Discover card's thirty seconds (the owner, 2026-12-20: "Hoe weet ik dan of het vet is voor dat ik besluit te downloaden?"):
// the album's own preview, from Deezer through the server's resolver (/api/discover/preview), played in an <audio> of this page's
// own — as a held cover's is (lib/preview), never the player's: nothing is queued, nothing takes the page over, and a tap stops it
// again. One at a time. A card whose album has no preview gets no button at all once the server says so (a 204): `silent` keeps
// those, so a look back at the same card sees no button rather than asking again. The address is kept by the card's key too, so a
// second tap plays without asking: the server keeps the answer ten minutes either way (deezer::KEPT_SECS).
import { previewDiscover } from './api';
import { toast } from './toast.svelte';

/** What plays, by the card's key: `heard` the one playing, `asking` the one still being resolved. */
export const thirty = $state({ heard: null as string | null, asking: null as string | null });

/** The cards whose album Deezer has no preview of (the server's 204), by key: no button, and no second ask. */
export const silent = $state<Record<string, boolean>>({});

/** The addresses already resolved, by the card's key. */
const urls = new Map<string, string>();

/** The page's one element for it, made on the first tap (a browser wants the tap that plays). */
let el: HTMLAudioElement | null = null;

/** Whether a card draws the button: not where its album was found to have nothing to hear. */
export const canHear = (key: string) => !silent[key];

/** The card's thirty seconds: playing again stops it; otherwise its address is resolved (kept, or the server's) and played, and
 *  a card whose album has none loses its button for the rest of this look. */
export async function hear(key: string, artist: string, album: string) {
  if (thirty.heard === key) return stop();
  stop();
  thirty.asking = key;
  try {
    const url = urls.get(key) ?? (await resolve(key, artist, album));
    if (!url) return;
    el ??= new Audio();
    el.src = url;
    el.onended = () => {
      if (thirty.heard === key) thirty.heard = null;
    };
    await el.play().catch(() => {
      throw new Error('It could not be played here.');
    });
    thirty.heard = key;
  } catch (e) {
    toast.fail(e, `Could not hear ${album}`);
  } finally {
    thirty.asking = null;
  }
}

/** Stops what plays: the card's button goes back to Play. */
export function stop() {
  thirty.heard = null;
  if (el) {
    el.pause();
    el.removeAttribute('src');
  }
}

/** The album's one preview, or null where Deezer has no album that is both this title and this artist (the server's 204: the
 *  card keeps no button, and never asks twice for the same album). */
async function resolve(key: string, artist: string, album: string): Promise<string | null> {
  const found = await previewDiscover(artist, album);
  if (!found) {
    silent[key] = true;
    return null;
  }
  urls.set(key, found.url);
  return found.url;
}
