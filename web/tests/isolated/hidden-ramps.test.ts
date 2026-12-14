// A hidden page's player (0.19.2, the owner 2026-12-10): hidden, a page's timers wake about once a second (the desktop
// app in the tray, a browser tab behind others), and a page that is silent stays hidden. A start from rest (Start and
// stop's ramp, a vinyl's declick) stepped by timers then holds the sound silent up to a second and steps it up: a plop.
// Run on the audio clock, it comes up on time whatever the timers do. lib/localPlayer, the real one, on
// tests/harness/fakeStream with Web Audio (tests/harness/fakeAudioContext); its timers made late as a hidden page's.
import { afterEach, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { heardGain } from '../harness/fakeAudioContext.ts';
import { audio, fromRest, player, runFor, settle, track } from '../harness/fakeStream.ts';

const { local, playQueue, togglePlay } = player;
const { prefs } = await import('../../src/lib/prefs.svelte.ts');

const g = globalThis as Record<string, unknown>;
const onTime = globalThis.setTimeout;
/** `ms` on the wall's clock (the audio clock's too), the test's own wait never made late. */
const wall = (ms: number) => new Promise((r) => onTime(r, ms));
/** Hidden: every timer of the page's wakes a second late at the soonest (no earlier than a second from now). */
function hidden(on: boolean) {
  g.setTimeout = on ? (run: () => void, ms = 0, ...a: unknown[]) => onTime(run, Math.max(ms, 1000), ...a) : onTime;
}
const kept = { ...prefs.startStop };

beforeEach(fromRest);
afterEach(() => {
  hidden(false);
  prefs.startStop = { ...kept };
});

/** `a` played 20 s in, then paused with its ramp (on time): how loud it was heard playing. */
async function pausedAfterPlaying(mode: 'fade' | 'vinyl') {
  prefs.startStop = { ...kept, mode, ms: 300, stopMs: 300, skips: false };
  playQueue([track('a', 200)]);
  await settle();
  await runFor(20);
  const full = heardGain(audio);
  assert.ok(full > 0, `heard playing (${full})`);
  togglePlay();
  await wall(700);
  await settle();
  assert.ok(audio.paused, 'paused, its ramp run');
  return full;
}

test('a hidden page fading in from rest is fully heard once its ramp is over, never held silent', async () => {
  const full = await pausedAfterPlaying('fade');
  hidden(true);
  togglePlay();
  assert.equal(local.paused, false);
  await wall(600);
  const now = heardGain(audio);
  assert.ok(Math.abs(now - full) < full * 0.02, `heard at ${now}, ${(now / full).toFixed(2)} of playing, 0.3 s after its 0.3 s fade`);
});

test('a hidden page spinning up a vinyl from rest is heard at once, its declick on time', async () => {
  const full = await pausedAfterPlaying('vinyl');
  hidden(true);
  togglePlay();
  await wall(300);
  const now = heardGain(audio);
  assert.ok(Math.abs(now - full) < full * 0.02, `heard at ${now}, ${(now / full).toFixed(2)} of playing, 0.3 s after its 15 ms declick`);
});
