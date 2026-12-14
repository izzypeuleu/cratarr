// What a list's cover asks (lib/coverSize coverAsk; 0.19.1, the owner, 2026-12-08): never before its box has a size, and a cover
// that failed whole (the player asks it so) is still asked at a list's size, where its record's answers.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { coverAsk } = await import('../src/lib/coverSize.ts');

const TRACK = '/api/cover/cratarr/tr-53226';

/** The asks a list's cover makes as its box goes from unmeasured to `boxes`, in order, each once. */
function asks(boxes: number[], failed: Record<string, true> = {}) {
  const out: string[] = [];
  for (const box of [0, ...boxes]) {
    const a = coverAsk(TRACK, false, box, failed);
    if ('ask' in a && out.at(-1) !== a.ask) out.push(a.ask);
  }
  return out;
}

test('a box that gets its size after mount: asked once, sized', () => {
  assert.deepEqual(coverAsk(TRACK, false, 0, {}), { measure: true }, 'nothing asked before its box has a size');
  assert.deepEqual(asks([120, 140]), [`${TRACK}?size=160`]);
});

test('a cover that failed whole is asked again at its size', () => {
  assert.deepEqual(asks([120], { [TRACK]: true }), [`${TRACK}?size=160`]);
});

test('one that failed at its size: the stand-in', () => {
  assert.deepEqual(coverAsk(TRACK, false, 120, { [`${TRACK}?size=160`]: true }), { standin: true });
});

test("the player's whole cover: asked whole, its failure the stand-in", () => {
  assert.deepEqual(coverAsk(TRACK, true, 0, {}), { ask: TRACK });
  assert.deepEqual(coverAsk(TRACK, true, 0, { [TRACK]: true }), { standin: true });
});
