// The sleep timer at the app's door (lib/player/sleepTimer): the app's camelCase report read into the server's Sleep, the one
// shape the page holds, and a Sleep handed to the app camelCase again.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { sleepFromApp, sleepToApp } = await import('../src/lib/player/sleepTimer.ts');

test("the app's report reads as the server's Sleep: a time, or the end of the track", () => {
  assert.deepEqual(sleepFromApp({ atMs: 1_000, endOfTrack: false }), { at_ms: 1_000, end_of_track: false });
  assert.deepEqual(sleepFromApp({ atMs: null, endOfTrack: true }), { at_ms: null, end_of_track: true });
});

test('a timer that is off, or a report that says nothing readable, is none', () => {
  assert.equal(sleepFromApp({ atMs: null, endOfTrack: false }), null);
  assert.equal(sleepFromApp({ atMs: 'soon', endOfTrack: 'yes' }), null);
  assert.equal(sleepFromApp(null), null);
  assert.equal(sleepFromApp('x'), null);
});

test('a Sleep hands to the app camelCase; none clears it', () => {
  assert.deepEqual(sleepToApp({ at_ms: 1_000, end_of_track: false }), { atMs: 1_000, endOfTrack: false });
  assert.deepEqual(sleepToApp({ at_ms: null, end_of_track: true }), { atMs: null, endOfTrack: true });
  assert.deepEqual(sleepToApp(null), { atMs: null, endOfTrack: false });
});

test('a Sleep handed to the app and reported back is the same Sleep', () => {
  for (const s of [{ at_ms: 1_700_000_000_000, end_of_track: false }, { at_ms: null, end_of_track: true }]) {
    assert.deepEqual(sleepFromApp(sleepToApp(s)), s);
  }
});
