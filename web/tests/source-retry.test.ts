// A stream's source taken away (lib/sourceRetry.ts). On iPhone and iPad this player runs on a ManagedMediaSource, which
// the browser detaches when the audio route changes (a car, a headset), on an interruption, and while the page is in the
// background; every write into a detached source then throws InvalidStateError. The owner's iPhone logged 167 of those
// over one drive (2026-12-22, what="track failed", ms="closed"), and the player took each for a track that failed and
// skipped it, which is the silence in the car. A closed source is not a failed track: the stream is opened again where
// the queue has got to, a few times in a row, and only then does the track fail. What is pinned here is that decision in
// full - every readyState the player can read, every place it could open at, and the allowance from its first try to
// past its last - as the player's appendTrack reads it. The detachment itself is the browser's and is in the player's
// log, as no MediaSource exists in Node to reproduce it.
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

/** The player's question, one stream's readyState with a place to open at unless one is given: 12.5 s into a track. */
const policy = (readyState: 'closed' | 'open' | 'ended' | null, tries: number, place: number | null = 12.5) =>
  answer({ readyState, tries, at: place });

/** Every readyState a MediaSource is read in by the player, and the one where it has no stream at all. */
const STATES = ['closed', 'open', 'ended', null] as const;

const TRIES = lib?.SOURCE_TRIES ?? 0;

test('the allowance is a few tries: more than one, and few enough that a source gone costs a track and not the queue', () => {
  assert.ok(TRIES > 1, 'the allowance is not in the tree: src/lib/sourceRetry.ts answers nothing');
  assert.ok(Number.isInteger(TRIES), `${TRIES} is not a whole number of tries`);
  assert.ok(TRIES < 10, `${TRIES} tries is not a stream opened again "a few times in a row"`);
});

test('a source taken away is opened again on every try inside the allowance, and not one past it', () => {
  for (let tries = 0; tries < TRIES; tries++) assert.equal(policy('closed', tries), 'reopen', `on try ${tries + 1}`);
  assert.equal(policy('closed', TRIES), 'fail', `try ${TRIES + 1} is past the allowance`);
  assert.equal(policy('closed', TRIES + 5), 'fail', 'and every try after it');
});

test('a source that will not come back is tried the allowance and then lets the track fail, as it did before', () => {
  // The player's own loop in appendTrack: ask, and on a reopen try again with one more try spent.
  let tries = 0;
  let opened = 0;
  for (; opened <= 50; opened++) {
    if (policy('closed', tries) === 'fail') break;
    tries++;
  }
  assert.equal(opened, TRIES, `the stream was opened again ${opened} times for one source taken away`);
  assert.equal(policy('closed', tries), 'fail', 'and then the track fails as any other, so the queue goes on');
});

test('a closed source with no place to open at opens nothing, however many tries are left', () => {
  for (let tries = 0; tries <= TRIES + 5; tries++) assert.equal(policy('closed', tries, null), 'fail', `on try ${tries + 1}`);
});

test('a place at the top of a track is still a place: the stream opens again there', () => {
  for (let tries = 0; tries < TRIES; tries++) assert.equal(policy('closed', tries, 0), 'reopen', `on try ${tries + 1}`);
  assert.equal(policy('closed', TRIES, 0), 'fail', 'the allowance is the same wherever the place is');
});

test("an open source never opens again: what failed there is the track's own", () => {
  for (let tries = 0; tries <= TRIES + 5; tries++) assert.equal(policy('open', tries), 'fail', `on try ${tries + 1}`);
});

test('an ended source never opens again: it is opened where it is written, not afresh', () => {
  // An ended stream is written into again by removing from it (localPlayer's place), never by a new source: reopening
  // would throw away the queue's last tracks, which are all that is in it.
  for (let tries = 0; tries <= TRIES + 5; tries++) assert.equal(policy('ended', tries), 'fail', `on try ${tries + 1}`);
  assert.equal(policy('ended', 0, null), 'fail', 'nor with nowhere to open');
});

test('no stream at all never opens again: there is nothing to open', () => {
  for (let tries = 0; tries <= TRIES + 5; tries++) assert.equal(policy(null, tries), 'fail', `on try ${tries + 1}`);
});

test('the whole policy in one table: only a closed source, with a place, inside the allowance opens again', () => {
  // Every question the player can ask it: 4 readyStates, the allowance from its first try to five past it, and no place,
  // the top of a track, and a place inside one. The rule, as the owner asked for it, in one line of this test's own.
  for (const readyState of STATES)
    for (let tries = 0; tries <= TRIES + 5; tries++)
      for (const place of [null, 0, 12.5])
        assert.equal(
          answer({ readyState, tries, at: place }),
          readyState === 'closed' && place !== null && tries < TRIES ? 'reopen' : 'fail',
          `${readyState} with ${place === null ? 'nowhere to open' : `a place at ${place}s`}, on try ${tries + 1}`,
        );
});
