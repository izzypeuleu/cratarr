// A stream's source taken away (lib/sourceRetry.ts). On iPhone and iPad this player runs on a ManagedMediaSource, which
// the browser detaches when the audio route changes (a car, a headset), on an interruption, and while the page is in the
// background; every write into a detached source then throws InvalidStateError. The owner's iPhone logged 167 of those
// over one drive (2026-12-22, what="track failed", ms="closed"), and the player took each for a track that failed and
// skipped it, which is the silence in the car. A closed source is not a failed track: the stream is opened again where
// the queue has got to, a few times in a row, and only then does the track fail. What is pinned here is that policy; the
// detachment itself is the browser's and is in the player's log, as no MediaSource exists in Node to reproduce it.
import { test } from 'node:test';
import assert from 'node:assert/strict';

// The policy is the player's alone, in its own module, so these tests ask that module for its answers; before it is in
// the tree there is nothing to ask, and that is the first thing said here - an assertion, not a load that fails.
const lib = (await import('../src/lib/sourceRetry.ts').catch(() => null)) as typeof import('../src/lib/sourceRetry.ts') | null;

/** The policy's answer for `q`; a test that runs before the module is in the tree says so by this assertion. */
function answer(q: { readyState: 'closed' | 'open' | 'ended' | null; tries: number; at: number | null }) {
  assert.ok(lib, 'src/lib/sourceRetry.ts is not in the tree: nothing answers for a source taken away');
  return lib.nextTry(q);
}

const TRIES = lib?.SOURCE_TRIES ?? 0;

test('the allowance is a few tries, and a closed source inside it opens the stream again where the queue stands', () => {
  assert.ok(TRIES > 1, 'the allowance is not in the tree: src/lib/sourceRetry.ts answers nothing');
  for (let tries = 0; tries < TRIES; tries++) assert.equal(answer({ readyState: 'closed', tries, at: 12.5 }), 'reopen', `on try ${tries + 1}`);
});

test('a closed source past the allowance lets the track fail, as it did before', () => {
  assert.equal(answer({ readyState: 'closed', tries: TRIES, at: 12.5 }), 'fail');
  assert.equal(answer({ readyState: 'closed', tries: TRIES + 5, at: 12.5 }), 'fail');
});

test("an open source never opens again: what failed there is the track's own", () => {
  assert.equal(answer({ readyState: 'open', tries: 0, at: 12.5 }), 'fail');
  assert.equal(answer({ readyState: 'open', tries: TRIES + 5, at: 12.5 }), 'fail');
});

test('a closed source with nowhere to open opens nothing: nothing is playing to go back to', () => {
  assert.equal(answer({ readyState: 'closed', tries: 0, at: null }), 'fail');
});

test('an ended source is not one taken away: it is opened where it is written, not afresh', () => {
  assert.equal(answer({ readyState: 'ended', tries: 0, at: 12.5 }), 'fail');
});
