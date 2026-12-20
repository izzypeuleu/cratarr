// When a page reloads for a new build (0.19.9, the owner, by question: "Reload between tracks"). A page that plays the music
// itself held its reload while it played, and played all night: the desktop app ran 0.19.7's page for hours after 0.19.8 went
// live. Now it reloads where a track ends and the next would start; Cratarr, told first that it plays the next track from its
// start, gives the queue back playing (its give-back to a page back within five minutes), so nothing is cut. Still never while
// something is typed or touched; paused, or not playing here, as before.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { reloadDue } = await import('../src/lib/updateMoment.ts');

const at = { served: 'main-B.js', own: 'main-A.js', tried: null, playsHere: true, playing: true, atBoundary: true, touchedAgoS: 600, typing: false };

test('a new build served, the page playing here: at a track change, never mid-track', () => {
  assert.equal(reloadDue(at), true);
  assert.equal(reloadDue({ ...at, atBoundary: false }), false, 'mid-track: it waits');
});

test('its own build, none served, or this build tried already: never', () => {
  assert.equal(reloadDue({ ...at, served: 'main-A.js' }), false);
  assert.equal(reloadDue({ ...at, served: null }), false);
  assert.equal(reloadDue({ ...at, tried: 'main-B.js' }), false);
});

test('touched in the last half minute, or something typed: never, a track change or not', () => {
  assert.equal(reloadDue({ ...at, touchedAgoS: 10 }), false);
  assert.equal(reloadDue({ ...at, typing: true }), false);
  assert.equal(reloadDue({ ...at, playing: false, touchedAgoS: 10 }), false);
});

test('paused, or the music not played here: at once, as before', () => {
  assert.equal(reloadDue({ ...at, playing: false, atBoundary: false }), true);
  assert.equal(reloadDue({ ...at, playsHere: false, atBoundary: false }), true);
});

test('at a track change it decides on what it knows: told and reloaded at once, never after a look on the network', async () => {
  const { stepOnce } = await import('../src/lib/updateMoment.ts');
  const did: string[] = [];
  const steps = (due: boolean, lookDone: Promise<void>) => ({
    look: () => (did.push('look'), lookDone),
    due: () => (did.push('due'), due),
    mark: () => void did.push('mark'),
    leave: async () => void did.push('leave'),
    reload: () => void did.push('reload'),
  });
  const never = new Promise<void>(() => {});
  await stepOnce(true, steps(true, never));
  assert.deepEqual(did, ['due', 'mark', 'leave', 'reload'], 'the next track from its start: no wait first');
  did.length = 0;
  await stepOnce(true, steps(false, never));
  assert.deepEqual(did, ['due'], 'not due: nothing more');
  did.length = 0;
  await stepOnce(false, steps(true, Promise.resolve()));
  assert.deepEqual(did, ['look', 'due', 'mark', 'reload'], 'elsewhere: it looks first, and reloads with no report');
  did.length = 0;
  await stepOnce(true, { ...steps(true, never), leave: async () => Promise.reject(new Error('away')) });
  assert.deepEqual(did, ['due', 'mark', 'reload'], 'a report that fails holds nothing');
});
