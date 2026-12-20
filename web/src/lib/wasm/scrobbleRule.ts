// Whether a counted play scrobbles from this device (decision 0091; 0.19.9, the owner: "Count, scrobble past floor"): as Last.fm
// and ListenBrainz have it, the track over 30 s and heard half its length or 4 min, whichever comes first. One rule,
// rules::scrobble::scrobbles from rules.wasm, the one Cratarr's own scrobbles go by: the page keeps no copy
// (tests/scrobble-floor.test.ts reads the server's cases).
import { instantiateRules } from './brakeRules';
import b64 from './rulesWasm';

/** rules.wasm's scrobble export: heard and length in ms, below 0 where not known (i64, so BigInt here); 1 or 0. */
export type ScrobbleExports = { scrobbles: (heardMs: bigint, lengthMs: bigint) => number };

/** The rule asked: `heard` and `length` in seconds, null where not known. */
export function scrobblesWith(x: ScrobbleExports, heard: number | null, length: number | null): boolean {
  const ms = (s: number | null) => BigInt(s === null ? -1 : Math.round(s * 1000));
  return x.scrobbles(ms(heard), ms(length)) === 1;
}

/** rules.wasm made ready as the page starts; null where it never started (then nothing is scrobbled from here, never unfloored). */
const scrobbleRuleReady: Promise<ScrobbleExports | null> = instantiateRules(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))).then(
  (x) => x as unknown as ScrobbleExports,
  (e) => (console.error('[scrobble] rules.wasm did not start: no play is scrobbled from here', e), null),
);

/** Whether a play heard `heard` s of `length` s scrobbles, once the rule is ready (a play ended before it waits for it). */
export const scrobblesOnce = (heard: number | null, length: number | null): Promise<boolean> =>
  scrobbleRuleReady.then((x) => !!x && scrobblesWith(x, heard, length));
