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
  play_replace: (ptr: number, len: number, current: number, added: number, start: number, keep: number, most: number) => number;
  added_waiting: (ptr: number, len: number, current: number) => number;
  queue_most: () => number;
  jump_place: (current: number, target: number, len: number) => number;
  play_queued: (ptr: number, len: number, current: number, at: number, count: number, most: number) => number;
};

/** A track's lane as the rules name them (add_place.json's): `own`, `next` (Play next's), `last` (Add to queue's),
 *  `radio`, `autoplay`, else one not known. */
const LANE: Record<string, number> = { own: 0, next: 1, radio: 2, autoplay: 3, last: 5 };
const NAMED = ['own', 'next', 'radio', 'autoplay', 'other', 'last'];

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

/** The queue a Play or a row's tap makes: each track's place before (the queue's length and on: the tracks played) and
 *  its lane now, and the place that starts. */
export type PlayNow = { order: { from: number; lane: string }[]; at: number };

/** rules::play_now: `added` tracks played from their `start` into the queue of `lanes`, `current` the playing track's place. */
export function playNowWith(x: QueueExports, lanes: readonly string[], current: number | null, added: number, start: number, most: number): PlayNow {
  return answerOf(x, withLanes(x, lanes, (p) => x.play_now(p, lanes.length, current ?? -1, added, start, most)));
}

/** rules::play_replace (SCENARIOS-PB): `added` tracks played from their `start` as a new queue in place of `lanes`', with
 *  the tracks added by hand still to come when `keep`, each where it would go. */
export function playReplaceWith(
  x: QueueExports,
  lanes: readonly string[],
  current: number | null,
  added: number,
  start: number,
  keep: boolean,
  most: number,
): PlayNow {
  return answerOf(x, withLanes(x, lanes, (p) => x.play_replace(p, lanes.length, current ?? -1, added, start, keep ? 1 : 0, most)));
}

/** rules::added_waiting: how many tracks added by hand are still to come, what a Play's sheet asks about. */
export function addedWaitingWith(x: QueueExports, lanes: readonly string[], current: number | null): number {
  return withLanes(x, lanes, (p) => x.added_waiting(p, lanes.length, current ?? -1));
}

/** A queue the rules made, read from their room and the room freed. */
function answerOf(x: QueueExports, ptr: number): PlayNow {
  const answer = new DataView(x.memory.buffer, ptr);
  const count = answer.getUint32(0, true);
  const at = answer.getUint32(4, true);
  const order = Array.from({ length: count }, (_, i) => ({ from: answer.getUint32(8 + 8 * i, true), lane: NAMED[answer.getUint32(12 + 8 * i, true)] ?? 'other' }));
  x.queue_free(ptr, 4 * (2 + 2 * count));
  return { order, at };
}

/** rules::jump_place: where a track tapped in the queue plays (the history holds only what played, decision 0033 amended);
 *  null for a played one, or any in a queue that ended: it plays again as a new entry (SCENARIOS-PB PB.14). */
export function jumpPlaceWith(x: QueueExports, current: number | null, target: number, len: number): number | null {
  const to = x.jump_place(current ?? -1, target, len);
  return to < 0 ? null : to;
}

/** rules::play_queued (SCENARIOS-PB PB.11): the queue a row's tap makes of a track already in it, at `matches`; null where
 *  play_now's is the answer (nothing playing, not queued). */
export function playQueuedWith(x: QueueExports, lanes: readonly string[], current: number | null, matches: readonly number[], most: number): PlayNow | null {
  return withLanes(x, lanes, (p) => {
    const at = matches.length ? x.queue_alloc(4 * matches.length) : 0;
    try {
      if (at) matches.forEach((m, i) => new DataView(x.memory.buffer, at).setUint32(4 * i, m, true));
      const made = x.play_queued(p, lanes.length, current ?? -1, at, matches.length, most);
      return made ? answerOf(x, made) : null;
    } finally {
      if (at) x.queue_free(at, 4 * matches.length);
    }
  });
}

let rules: QueueExports | null = null;
/** rules.wasm made ready, as the page starts (and in the tests, which wait for it). */
export const queueRulesReady: Promise<void> = instantiateRules(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))).then(
  (x) => void (rules = x as unknown as QueueExports),
  (e) => console.error('[queue] rules.wasm did not start: tracks added by hand go at the end', e),
);

/** Whether rules.wasm is ready: a Play waits for it (lib/player/port), so the sheet counts by the rule. */
export const queueRulesStarted = () => rules !== null;

/** The queue a Play makes in place of the one playing, at most the rules' many. Without the rule (not ready, or it never
 *  started): the tracks played, from their start, and with `keep` every track added by hand still to come after them, in
 *  its order: none dropped unasked (SCENARIOS-PB PB.8), their places the rule's to say. */
export function replaceOrder(lanes: readonly string[], current: number | null, added: number, start: number, keep: boolean): PlayNow {
  if (rules) return playReplaceWith(rules, lanes, current, added, start, keep, rules.queue_most());
  const from = Math.min(start, Math.max(added - 1, 0));
  const played = Array.from({ length: added - from }, (_, i) => ({ from: lanes.length + from + i, lane: 'own' }));
  const waiting = (l: string, i: number) => keep && current !== null && i > current && (l === 'next' || l === 'last');
  const hand = lanes.flatMap((l, i) => (waiting(l, i) ? [{ from: i, lane: l }] : []));
  return { order: [...played, ...hand], at: 0 };
}

/** The tracks added by hand a Play's sheet asks about, once rules.wasm is ready; none until then (a Play waits for it;
 *  where it never starts, they are kept unasked). */
export function addedWaiting(lanes: readonly string[], current: number | null): number {
  return rules ? addedWaitingWith(rules, lanes, current) : 0;
}

/** The rule's place for a track tapped in the queue, once rules.wasm is ready (null: a new entry); where it is until then. */
export function jumpPlace(current: number | null, target: number, len: number): number | null {
  return rules ? jumpPlaceWith(rules, current, target, len) : target;
}

/** The queue a row's tap of a track already queued makes, once rules.wasm is ready; null (play_now's) until then. */
export function queuedOrder(lanes: readonly string[], current: number | null, matches: readonly number[]): PlayNow | null {
  return rules ? playQueuedWith(rules, lanes, current, matches, rules.queue_most()) : null;
}

/** The queue a row's tap of tracks not queued makes, once rules.wasm is ready; null until then (the player's own splice). */
export function nowOrder(lanes: readonly string[], current: number | null, added: number): PlayNow | null {
  return rules ? playNowWith(rules, lanes, current, added, 0, rules.queue_most()) : null;
}

/** The rule's place, once rules.wasm is ready; at the end until then. */
export function addPlace(lanes: readonly string[], current: number | null, by: 'next' | 'last'): number {
  return rules ? addPlaceWith(rules, lanes, current, by) : lanes.length;
}
