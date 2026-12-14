// The announce mixer's envelope (lib/announceMixer duckEnvelope), the app's AnnouncerMixerTest one for one: a clip loud for a while
// and silent to its end, under steady music, its gain read at the end of each 10 ms block. And its loudness, a block at a time.
// Red first: the stub never ducks.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { ATTACK_MS, BLOCK_MS, DUCK, HOLD_MS, LOOK_AHEAD_MS, RELEASE_MS, duckEnvelope, loudnessOf, riseCurve } = await import('../src/lib/announceMixer.ts');

const rate = 48_000;
const block = (rate * BLOCK_MS) / 1000;
/** A clip `ms` long whose loudness is speech for its first `loudMs`. */
function clip(ms: number, loudMs: number) {
  const frames = (rate * ms) / 1000;
  const loudness = Float32Array.from({ length: Math.ceil(frames / block) }, (_, i) => (i * BLOCK_MS < loudMs ? 0.5 : 0));
  return { frames, loudness };
}
/** The block (10 ms) the gain is first `ok` at, after `afterMs`, in ms; past the envelope's end the gain is full. */
function firstMs(gains: Float32Array, ok: (g: number) => boolean, afterMs = -1): number | null {
  for (let i = 0; i < gains.length; i++) if (i * 10 > afterMs && ok(gains[i])) return i * 10;
  return ok(1) ? gains.length * 10 : null;
}

test('the music goes down with the speech and up after it, and the clip ends', () => {
  const c = clip(2000, 1000);
  const e = duckEnvelope(c.loudness, block, c.frames, rate);
  // Down at the duck within the attack (and a block), from the first speech.
  const down = firstMs(e.gains, (g) => g <= DUCK + 0.01);
  assert.ok(down !== null && down <= ATTACK_MS + 10, `down at ${down} ms`);
  // Back to full within look-ahead + hold + release (and a block) after the last speech (at 1000 ms).
  const upBy = 1000 + LOOK_AHEAD_MS + HOLD_MS + RELEASE_MS + 10;
  const up = firstMs(e.gains, (g) => g >= 0.999, 1000);
  assert.ok(up !== null && up <= upBy, `up at ${up} ms, by ${upBy} expected`);
  assert.ok(up! > 1000 + HOLD_MS, `still down at ${up} ms only after the speech's hold`);
  // Out once the clip has played and the music is up: at its end, not at a give-up.
  assert.ok(e.endMs <= 2000 + 10, `ended at ${e.endMs} ms`);
  // Its moments, in the clip's time.
  assert.ok(e.ducked !== null && e.ducked >= 0 && e.ducked <= ATTACK_MS + 10, `ducked mark ${e.ducked}`);
  assert.equal(e.speechEnd, 1000);
  assert.ok(e.released !== null && e.released <= upBy, `released mark ${e.released}`);
});

test("speech to the clip's end still lets the music up and the clip end (the app's live bug, 2026-10-24)", () => {
  const c = clip(1200, 1190);
  const e = duckEnvelope(c.loudness, block, c.frames, rate);
  const upBy = 1190 + LOOK_AHEAD_MS + HOLD_MS + RELEASE_MS + 10;
  const up = firstMs(e.gains, (g) => g >= 0.999, 1190);
  assert.ok(up !== null && up <= upBy, `up at ${up} ms, by ${upBy} expected`);
  assert.ok(e.endMs <= up! + 10, `ended at ${e.endMs} ms, the music up at ${up}`);
});

test('a clip given up lets the music rise at the release, not at once', () => {
  const c = clip(2000, 2000);
  const e = duckEnvelope(c.loudness, block, c.frames, rate);
  const at300 = e.gains[29];
  assert.ok(at300 <= DUCK + 0.01, `down at 300 ms: ${at300}`);
  const gains = riseCurve(at300, rate);
  assert.ok(gains[0] < 0.5, `rose at once: ${gains[0]}`);
  const up = firstMs(gains, (g) => g >= 0.999);
  assert.ok(up !== null && up >= 10 && up <= RELEASE_MS + 10, `up after ${up} ms`);
});

test("a clip's loudness: each block's RMS of its channels' mean", () => {
  const frames = block * 3;
  const left = new Float32Array(frames);
  const right = new Float32Array(frames);
  // Block 0 loud (0.5 on both), block 1 the channels cancelling out (silence in their mean), block 2 silent.
  for (let f = 0; f < block; f++) left[f] = right[f] = 0.5;
  for (let f = block; f < 2 * block; f++) (left[f] = 0.5), (right[f] = -0.5);
  const l = loudnessOf([left, right], rate);
  assert.equal(l.blockFrames, block);
  assert.deepEqual([...l.loudness].map((x) => Math.round(x * 1000) / 1000), [0.5, 0, 0]);
});
