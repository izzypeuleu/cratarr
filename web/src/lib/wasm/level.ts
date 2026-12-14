// Levelling's one rule (SCENARIOS-TP18): rules::level from rules.wasm, the same function the app calls through rules-ffi and
// the server's gain answer through the rules crate. The page keeps no copy of it (the duplicates ratchet).
import type { TrackGain } from '../api';
import { instantiateRules } from './brakeRules';
import b64 from './rulesWasm';

/** rules.wasm's levelling exports: numbers in and out, a dB not known NaN, booleans 0 or 1. */
export type LevelExports = {
  level_factor: (track: number, album: number, albumWise: number, typical: number) => number;
  level_shown_db: (track: number, album: number, albumWise: number, typical: number) => number;
  level_known: (track: number, album: number, albumWise: number, typical: number) => number;
  level_album_wise: (hasAlbum: number, prevOf: number, nextOf: number, shuffled: number) => number;
  level_switch_ms: () => number;
};

/** A track's level: the factor its sound plays at (never above 1), the dB shown for it (1 decimal, the same on every device),
 *  and whether it is its own (measured) level. */
export type Level = { factor: number; shownDb: number; known: boolean };

const db = (x: number | null | undefined) => (typeof x === 'number' ? x : NaN);

/** The level a track plays at, from the server's gain answer (both nulls when the ask failed: nothing known), whether its album
 *  plays in its own order, and the Level sheet's choice for a track nothing was measured of (typical, else as it is). */
export function levelWith(x: LevelExports, g: TrackGain, albumWise: boolean, typical: boolean): Level {
  const a = [db(g.trackDown), db(g.albumDown), albumWise ? 1 : 0, typical ? 1 : 0] as const;
  return { factor: x.level_factor(...a), shownDb: x.level_shown_db(...a), known: x.level_known(...a) === 1 };
}

/** Whether the playing track's album plays in its own order: it has one, and a neighbour (`prevOf`/`nextOf`: there, of the
 *  same album id, put there by no lane) is of it, unshuffled. */
export const albumWiseWith = (x: LevelExports, hasAlbum: boolean, prevOf: boolean, nextOf: boolean, shuffled: boolean) =>
  x.level_album_wise(+hasAlbum, +prevOf, +nextOf, +shuffled) === 1;

let rules: LevelExports | null = null;
/** The rule, once rules.wasm is ready (as the page starts, before any sound); null until then. */
export const levelRules = () => rules;

if (typeof window !== 'undefined') {
  const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
  instantiateRules(bytes).then(
    (x) => (rules = x as unknown as LevelExports),
    (e) => console.error('[level] rules.wasm did not start: tracks play as they are', e),
  );
}
