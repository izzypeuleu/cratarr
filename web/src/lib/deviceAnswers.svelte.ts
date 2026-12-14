// What this device answers for itself (PREVIEW2's D18 to D20): crates, Sounds like and what comes next, worked out by the rules crate
// from what is kept (`index::device`), as the server would. In a browser by index.wasm, while reads come from the device; in the app
// the app holds the one copy and the page asks it (android's DeviceAnswers), as the tablet could not hold two. Asked through the door
// (lib/api's `read`): an answer of null goes where any read goes, to a last copy or the one out of reach line.
import { accountKey, whoOf } from './account';
import { inApp } from './app.svelte';
import { openReads } from './deviceIndex.svelte';
import { OWN } from './deviceReads';
import type { IndexEngine } from './indexEngine';
import type { PlaylistRowsAnswer } from './generated/PlaylistRowsAnswer';
import { readBytes } from './indexStore';
import { untrack } from 'svelte';
import { whenReached } from './reach.svelte';
import type { Crate, CrateFavourites, CrateLook, Playlist, PlaylistRow, QueueTrack, TempoBands } from './api';

/** Where the app answers. */
const APP_ANSWER = '/__device/answer';

/** What the rest of the page keeps and a device must go by: the plays not told yet, and the tracks that play here. Told by those who
 *  keep them (lib/output, lib/away), so this file reaches for neither. */
export const heldHere = { plays: (): unknown[] => [], tracks: (): string[] => [] };

const made = new WeakMap<IndexEngine, Promise<boolean>>();

/** How many answers wait on the library on this device being opened (the owner, 2026-11-08: the first answer with Cratarr away
 *  took 4 to 5 s on the tablet, so the page's loader says what it waits for). Read by lib/PageLoading. */
export const deviceOpening = $state({ asks: 0 });
/** Whether the app's copy is open: from its first answer until Cratarr answers again, when the app lets it go (android's
 *  DeviceAnswers.release at any answer from Cratarr). */
let appOpen = false;
whenReached.add(() => (appOpen = false));

/** `ask` run with the loader told, when the library on this device opens for it. Counted untracked: an ask made inside a page's
 *  own effect would else read the count it writes and run again for good (0.16.1's preview on the tablet, 2026-11-08: the Library
 *  asked its crates once a second, "Opening the library on this device" never ending, effect_update_depth_exceeded). */
async function opening<T>(cold: boolean, ask: () => Promise<T>): Promise<T> {
  if (!cold) return ask();
  untrack(() => deviceOpening.asks++);
  try {
    return await ask();
  } finally {
    untrack(() => deviceOpening.asks--);
  }
}
let toldPlays = '[]';

/** The device made ready over this engine's index, once: its sounds and the account's own, what is kept of them. */
function ready(e: IndexEngine, who: string): Promise<boolean> {
  let done = made.get(e);
  if (!done) {
    done = Promise.all([readBytes(who, 'sounds'), readBytes(who, 'own')]).then(([sounds, own]) => {
      if (sounds) e.loadSounds(sounds);
      if (own) e.loadOwn(own);
      toldPlays = '[]';
      // What the first ask of each kind would make (the similarity, Radio's index) made now, while the page says it opens the library
      // here: the first Sounds like or pick after it is answered at once (0.17).
      const open = e.openDevice();
      if (open) e.ask({ ask: 'warm' });
      return open;
    });
    made.set(e, done);
  }
  return done;
}

/** The answer to what is asked; null where this device has none. */
export async function deviceAsk<T>(asked: Record<string, unknown>): Promise<T | null> {
  if (inApp) {
    const res = await opening(!appOpen, () => fetch(`${APP_ANSWER}?ask=${encodeURIComponent(JSON.stringify(asked))}`, { cache: 'no-store' }));
    if (!res.ok) return null;
    appOpen = true;
    return (await res.json()) as T;
  }
  const account = accountKey();
  const held = account === null ? null : await openReads();
  if (!held || !(await opening(!made.has(held.engine), () => ready(held.engine, whoOf(account))))) return null;
  const plays = JSON.stringify(heldHere.plays());
  if (plays !== toldPlays) {
    held.engine.ask({ ask: 'plays', plays: heldHere.plays() });
    toldPlays = plays;
  }
  return held.engine.ask<T>(asked);
}

const now = () => Math.floor(Date.now() / 1000);
/** Only Cratarr's own library is held here. */
const ours = (source?: string) => !source || source === OWN;

export const deviceCrates = async (source?: string, without?: string[]) => (ours(source) ? deviceAsk<Crate[]>({ ask: 'crates', without: without ?? [], now: now() }) : null);

export const deviceCrate = <T>(id: string) => deviceAsk<T>({ ask: 'crate', id });

const lookOf = (favourites: CrateFavourites | undefined, albums: CrateFavourites | undefined, look: CrateLook) => ({
  favourites,
  favourite_albums: albums,
  without: look.without ?? [],
  filter: look.filter ?? [],
  order: look.order,
  down: !!look.down,
  ...(look.records ? { records: look.records } : {}),
});

export const deviceCrateRows = async <T>(id: string, offset: number, limit: number, source: string | undefined, favourites: CrateFavourites | undefined, albums: CrateFavourites | undefined, look: CrateLook) =>
  ours(source) ? deviceAsk<T>({ ask: 'rows', id, offset, limit, ...lookOf(favourites, albums, look), now: now() }) : null;

export const deviceCrateTempo = async (id: string, source: string | undefined, favourites: CrateFavourites | undefined, albums: CrateFavourites | undefined, look: CrateLook) =>
  ours(source) ? deviceAsk<TempoBands>({ ask: 'tempo', id, ...lookOf(favourites, albums, look), now: now() }) : null;

/** The account's playlists, as `/api/state` lists them, and a playlist's rows, as `/api/playlists/{id}/rows` gives them: the tracks this
 *  device holds of it (0.17: the Playlists page and a playlist's panel with Cratarr out of reach). */
export const devicePlaylists = async (source?: string) => (ours(source) ? deviceAsk<Playlist[]>({ ask: 'playlists' }) : null);
// The device's rows say no switch (LC11's device rows wait for the device index to draw them by it): drawn leaving no library
// out, as the server's answer says it (PlaylistRowsAnswer, SCENARIOS-S3 T2).
export const devicePlaylistRows = async (id: string, source?: string): Promise<PlaylistRowsAnswer | null> => {
  if (!ours(source)) return null;
  const a = await deviceAsk<{ source: string; rows: PlaylistRow[]; without?: string[] }>({ ask: 'playlist_rows', id });
  return a && { source: a.source, rows: a.rows, without: a.without ?? [] };
};

/** What comes next among what plays here, with no notice of what cannot. The draw is what `rng` is on the server: this pick's own. */
export const devicePick = (ask: Record<string, unknown>) => deviceAsk<{ tracks: QueueTrack[] }>({ ask: 'pick', ...ask, here: heldHere.tracks(), draw: Math.floor(Math.random() * Number.MAX_SAFE_INTEGER), now: now() });
