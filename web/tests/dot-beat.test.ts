// The playing dots step, never animate frame by frame (0.19.9). Their CSS animation ran `infinite`, so wherever a playing
// card showed, Chromium's compositor drew every frame: the desktop app's GPU process at ~117% of a core, for three dots.
// Now one beat for all of them, four steps a second, and each dot's look a fixed style per step: the same wave of height
// and brightness, a redraw four times a second. Still (paused), reduced motion and Animations off: as before.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { dotLevel, LEVELS, STEP_MS } = await import('../src/lib/dotWave.ts');

test('each dot goes low, half, high, half, the next a step behind: a wave', () => {
  assert.equal(LEVELS, 4);
  assert.deepEqual([0, 1, 2, 3, 4].map((p) => dotLevel(p, 0)), [0, 1, 2, 1, 0]);
  assert.deepEqual([0, 1, 2, 3].map((i) => dotLevel(2, i)), [2, 1, 0, 1]);
  assert.ok(STEP_MS >= 200, 'no more than five steps a second');
});
