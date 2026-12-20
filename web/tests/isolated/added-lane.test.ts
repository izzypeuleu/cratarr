// Add to queue's tracks in a lane of their own (SCENARIOS-PB PB.8; the owner, 2026-12-14): `last`, Play next's staying
// `next`, so a Play that keeps them puts each back where it would go. Both are still added by hand wherever that counts:
// an exclusion leaves them (chosen), the queue sheet shows them as one, a queue Cratarr plays here keeps their lanes.
// The real player on tests/harness/fakeStream.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fromRest, player, settle, track } from '../harness/fakeStream.ts';

// Imported once the harness is up (its loader), each failing on its own.
const { enqueue, local, playOnCommand, playQueue } = player;
const { excludeGlobally } = await import('../../src/lib/exclusions.svelte.ts');
const { laneEnd } = await import('../../src/lib/queueRequests.ts');
const read = (f: string) => readFileSync(new URL(`../../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
beforeEach(fromRest);

const lane = (id: string) => local.queue.find((t) => t.id === id)?.lane;
const album = (name: string, n: number) => Array.from({ length: n }, (_, i) => track(`${name}${i + 1}`, 100));

test("Play next's tracks are in the next lane, Add to queue's in the last", async () => {
  playQueue(album('a', 2), 0, 'A');
  enqueue([track('p', 100)], 'next');
  enqueue([track('q', 100)], 'last');
  await settle();
  assert.deepEqual([lane('a1'), lane('p'), lane('a2'), lane('q')], [undefined, 'next', undefined, 'last']);
});

test('a queue Cratarr plays here keeps its tracks added by Add to queue in their lane', async () => {
  playOnCommand({ command: 'play', index: 0, tracks: [track('a1', 100), { ...track('p', 100), lane: 'next' }, { ...track('q', 100), lane: 'last' }] });
  await settle();
  assert.deepEqual([lane('a1'), lane('p'), lane('q')], [undefined, 'next', 'last']);
});

test('a track excluded everywhere goes from the queue but where it was added by hand, by either', async () => {
  const added = (id: string, lane: 'next' | 'last') => ({ ...track(id, 100), lane });
  playQueue([track('a1', 100), added('p', 'next'), track('a2', 100), track('a3', 100), added('q', 'last')], 0, 'A');
  await settle();
  await excludeGlobally('cratarr', ['a3', 'p', 'q']);
  await settle();
  assert.deepEqual(local.queue.map((t) => t.id), ['a1', 'p', 'a2', 'q']);
});

test("the queue sheet's line: where the tracks added by hand end, Play next's and Add to queue's as one", () => {
  assert.equal(laneEnd('next', 'last'), false, 'no line between Play next and Add to queue');
  assert.equal(laneEnd('last', 'next'), false);
  assert.equal(laneEnd('next', undefined), true, "the album's go on");
  assert.equal(laneEnd('last', undefined), true);
  assert.equal(laneEnd('last', 'autoplay'), true, "Autoplay's begin");
  assert.equal(laneEnd(undefined, 'radio'), true, "Radio's begin");
  assert.equal(laneEnd(undefined, 'last'), false, "the album's then those added: as before, no line");
  assert.equal(laneEnd(undefined, undefined), false);
  assert.match(read('QueueSheet.svelte'), /class:lane-end=\{i > 0 && laneEnd\(np\.upcoming\[i - 1\]\.lane, t\.lane\)\}/, 'the sheet draws it so');
});
