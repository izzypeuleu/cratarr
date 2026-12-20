// A Discover card's thirty seconds (the owner, 2026-12-20: "Hoe weet ik dan of het vet is voor dat ik besluit te downloaden?"):
// the album's own preview, from Deezer through the server's resolver (/api/discover/preview), played in an <audio> of this page's
// own — as a held cover's is (lib/preview), never the player's: nothing is queued, nothing takes the page over, and a tap on what
// plays stops it again. One at a time, and the card tapped last is the one that plays: a look that answers after another card was
// tapped is dropped (lib/hearing's token), so a slow album cannot play over the one asked for after it.
//
// A card whose album has no preview gets no button at all once the server says so (a 204): `silent` keeps those, so a look back at
// the same card draws none rather than asking again. An address is kept ten minutes (lib/hearing: `KEEP_MS`, as the server keeps the
// answer) and forgotten the moment a play fails, since Deezer's signature is spent by then.
import { previewDiscover } from './api';
import { Hearing } from './hearing';
import { errorWords, Said } from './said';

/** What plays, by the card's key: `heard` the one sounding, `asking` the one still being resolved. */
export const thirty = $state({ heard: null as string | null, asking: null as string | null });

/** The cards whose album Deezer has no preview of (the server's 204), by key: no button, and no second ask. */
export const silent = $state<Record<string, boolean>>({});

/** Why a card's thirty seconds last failed, by its key: its cover's button turns to a red "!" (CoverPlay's `problem`). */
export const thirtyFailed = $state<Record<string, string>>({});

/** The page's one element for it, made on the first tap (a browser wants the tap that plays). */
let el: HTMLAudioElement | null = null;

/** The tokens and the addresses kept: the part a test can reach (this file's runes need Svelte's compiler). */
const hearing = new Hearing();

/** Whether a card draws the button: not where its album was found to have nothing to hear. */
export const canHear = (key: string) => !silent[key];

/** The card's thirty seconds: playing again stops it; otherwise its address is resolved — kept here for ten minutes, else asked of
 *  the server, which keeps the answer ten minutes either way — and played. A card whose album has none loses its button. */
export async function hear(key: string, artist: string, album: string) {
  if (thirty.heard === key) return stop();
  // Whatever played, or was still being asked for, is no longer the one that counts.
  stop();
  const mine = hearing.begin();
  thirty.asking = key;
  try {
    let url = hearing.url(key, Date.now());
    if (!url) {
      const found = await previewDiscover(artist, album);
      // Another card tapped, or a stop: this answer is no longer the one that counts.
      if (!hearing.current(mine)) return;
      if (!found) {
        silent[key] = true;
        return;
      }
      hearing.keepUrl(key, found.url, Date.now());
      url = found.url;
    }
    if (!hearing.current(mine)) return;
    el ??= new Audio();
    el.src = url;
    el.onended = () => {
      if (thirty.heard === key) thirty.heard = null;
    };
    await el.play().catch((e) => {
      // A tap that came while this one started has stopped it already (its pause and its own src): the address kept is good
      // still — it is the newer tap's, or the next one's — so only the play that counts forgets it, a spent signature then.
      if (!hearing.forgetIf(mine, key)) throw e;
      throw new Said('It could not be played here.');
    });
    // The play that started is the one that counts: a tap that came while it started has already stopped and replaced it.
    if (!hearing.current(mine)) return;
    delete thirtyFailed[key];
    thirty.heard = key;
  } catch (e) {
    if (!hearing.current(mine)) return;
    thirtyFailed[key] = errorWords(e, 'It could not be played.');
  } finally {
    if (hearing.current(mine)) thirty.asking = null;
  }
}

/** Stops what plays or is being resolved: the card's button goes back to Play, and a look still in flight is dropped. */
export function stop() {
  hearing.stop();
  thirty.heard = null;
  thirty.asking = null;
  if (el) {
    el.pause();
    el.removeAttribute('src');
  }
}
