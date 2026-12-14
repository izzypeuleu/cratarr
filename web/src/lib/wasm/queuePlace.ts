// Where tracks added by hand go, as one rule (decision 0033, amended): rules::add_place from rules.wasm, the same function
// Cratarr's queue places by. The page keeps no copy of it (tests/queue-place.test.ts).
import { instantiateRules } from './brakeRules';
import b64 from './rulesWasm';

/** rules.wasm's queue exports: the lanes as one byte each in room the page asks for and frees. */
export type QueueExports = {
  memory: WebAssembly.Memory;
  queue_alloc: (len: number) => number;
  queue_free: (ptr: number, len: number) => void;
  add_place: (ptr: number, len: number, current: number, last: number) => number;
  play_now: (ptr: number, len: number, current: number, added: number, start: number, most: number) => number;
  queue_most: () => number;
  jump_place: (current: number, target: number, len: number) => number;
};

/** A track's lane as the rules name them (add_place.json's): `own`, `next`, `radio`, `autoplay`, else one not known. */
const LANE: Record<string, number> = { own: 0, next: 1, radio: 2, autoplay: 3 };
const NAMED = ['own', 'next', 'radio', 'autoplay', 'other'];

/** The lanes written into room of the rules' own, for `call`; freed after. */
function withLanes<T>(x: QueueExports, lanes: readonly string[], call: (ptr: number) => T): T {
  const ptr = lanes.length ? x.queue_alloc(lanes.length) : 0;
  try {
    if (ptr) new Uint8Array(x.memory.buffer, ptr, lanes.length).set(lanes.map((l) => LANE[l] ?? 4));
    return call(ptr);
  } finally {
    if (ptr) x.queue_free(ptr, lanes.length);
  }
}

/** The place tracks added by hand go: Play next (`next`) or Add to queue (`last`), `current` the playing track's place. */
export function addPlaceWith(x: QueueExports, lanes: readonly string[], current: number | null, by: 'next' | 'last'): number {
  return withLanes(x, lanes, (ptr) => x.add_place(ptr, lanes.length, current ?? -1, by === 'last' ? 1 : 0));
}

/** The queue a Play makes (Play is play now): each track's place before (the queue's length and on: the tracks played) and
 *  its lane now, and the place that starts. */
export type PlayNow = { order: { from: number; lane: string }[]; at: number };

/** rules::play_now: `added` tracks played from their `start` into the queue of `lanes`, `current` the playing track's place. */
export function playNowWith(x: QueueExports, lanes: readonly string[], current: number | null, added: number, start: number, most: number): PlayNow {
  const ptr = withLanes(x, lanes, (p) => x.play_now(p, lanes.length, current ?? -1, added, start, most));
  const answer = new DataView(x.memory.buffer, ptr);
  const count = answer.getUint32(0, true);
  const at = answer.getUint32(4, true);
  const order = Array.from({ length: count }, (_, i) => ({ from: answer.getUint32(8 + 8 * i, true), lane: NAMED[answer.getUint32(12 + 8 * i, true)] ?? 'other' }));
  x.queue_free(ptr, 4 * (2 + 2 * count));
  return { order, at };
}

/** rules::jump_place: where a track tapped in the queue plays (the history holds only what played, decision 0033 amended). */
export function jumpPlaceWith(x: QueueExports, current: number | null, target: number, len: number): number {
  return x.jump_place(current ?? -1, target, len);
}

let rules: QueueExports | null = null;
/** rules.wasm made ready, as the page starts (and in the tests, which wait for it). */
export const queueRulesReady: Promise<void> = instantiateRules(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))).then(
  (x) => void (rules = x as unknown as QueueExports),
  (e) => console.error('[queue] rules.wasm did not start: tracks added by hand go at the end', e),
);

/** The queue a Play makes, at most the rules' many; until rules.wasm is ready, the tracks played alone, from their start. */
export function playOrder(lanes: readonly string[], current: number | null, added: number, start: number): PlayNow {
  if (rules) return playNowWith(rules, lanes, current, added, start, rules.queue_most());
  const from = Math.min(start, Math.max(added - 1, 0));
  return { order: Array.from({ length: added - from }, (_, i) => ({ from: lanes.length + from + i, lane: 'own' })), at: 0 };
}

/** The rule's place for a track tapped in the queue, once rules.wasm is ready; where it is until then. */
export function jumpPlace(current: number | null, target: number, len: number): number {
  return rules ? jumpPlaceWith(rules, current, target, len) : target;
}

/** The rule's place, once rules.wasm is ready; at the end until then. */
export function addPlace(lanes: readonly string[], current: number | null, by: 'next' | 'last'): number {
  return rules ? addPlaceWith(rules, lanes, current, by) : lanes.length;
}
