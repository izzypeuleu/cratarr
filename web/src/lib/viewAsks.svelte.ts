// A shown playlist's views ask Cratarr only for what changed (SCENARIOS-0181): its rows, its profile and its suggestions follow the
// playlist's values, not the object a pushed state brings (0181.8); reads moving to the device and back change none of them (0181.9);
// and each view has one ask in flight, a new one aborting the one before (0181.6, 0181.10). On 0.17 a slow Cratarr, its reach
// flapping and every pushed state restarted all three, none cancelled: 184 asks in flight on 2026-11-27.
import type { Playlist } from './api';

/** A view's ask: one in flight at a time. A new one aborts the one before; the view gone, its ask in flight is aborted too. */
export class OneAsk {
  #now: AbortController | null = null;

  /** The signal for the next ask, the one before aborted first. */
  next(): AbortSignal {
    this.#now?.abort();
    this.#now = new AbortController();
    return this.#now.signal;
  }

  /** The view goes: its ask in flight is aborted. */
  stop() {
    this.#now?.abort();
    this.#now = null;
  }
}

/** Whether an error is an aborted ask's: no failure, so nothing shows it and nothing logs it. */
export const wasAborted = (e: unknown): boolean => (e as { name?: string } | null)?.name === 'AbortError';

/** What of a shown playlist its views read, each value its own: a pushed state bringing the same id, count and dead (a new object
 *  of the same playlist) changes none of them, so nothing that reads them asks again. Svelte reruns what reads a member of a
 *  replaced object, an equal one too (svelte 5.57); a derived primitive it does not. */
export function shownValues(of: () => Playlist | null) {
  const id = $derived(of()?.id ?? null);
  const count = $derived(of()?.count ?? null);
  const dead = $derived(of()?.dead ?? null);
  return {
    get id() {
      return id;
    },
    get count() {
      return count;
    },
    get dead() {
      return dead;
    },
  };
}

/** The device's playlists (lib/deviceAnswers: `count` the tracks it holds, `dead` none) with what it cannot say kept as Cratarr
 *  last said it (`said`): the whole count and the dead. A playlist Cratarr never said is the device's as it comes. */
export function keepSaid(device: Playlist[], said: Playlist[] | null | undefined): Playlist[] {
  const known = new Map((said ?? []).map((p) => [p.id, p]));
  return device.map((p) => {
    const s = known.get(p.id);
    return s ? { ...p, count: s.count, dead: s.dead } : p;
  });
}
