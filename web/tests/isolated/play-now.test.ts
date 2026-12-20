// A Play replaces the queue (decision 0033, amended 2026-12-14; SCENARIOS-PB PB.1, PB.2, PB.7, PB.8): an album's Play or
// Shuffle makes a new queue of its tracks, the first of them starting, and the queue it leaves is kept as it stood; the
// tracks added by hand still to come are kept, each in its place (Play next's right after the first new track, Add to
// queue's after the new tracks: each in a lane of its own), unless cleared (the sheet's Clear). A row's tap plays the track now and keeps the queue,
// its own tracks still its own (PB.4). The real player on tests/harness/fakeStream, placing through rules.wasm's
// play_replace.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, settle, track } from '../harness/fakeStream.ts';

const { enqueue, keptHere, local, playNow, playQueue } = player;
beforeEach(fromRest);

const ids = () => local.queue.map((t) => t.id);
const lane = (id: string) => local.queue.find((t) => t.id === id)?.lane;
const album = (name: string, n: number) => Array.from({ length: n }, (_, i) => track(`${name}${i + 1}`, 100));

/** Album A playing from a1, p added by Play next (right after a1) and q by Add to queue (after a4). */
async function playingWithAdded() {
  playQueue(album('a', 4), 0, 'A');
  enqueue([track('p', 100)], 'next');
  enqueue([track('q', 100)], 'last');
  await settle();
}

test('PB.1, PB.8: an album played replaces the queue; what was added by hand is kept, each in its place', async () => {
  await playingWithAdded();
  const [id, kept] = [keptHere.id, keptHere.list.length];
  playQueue(album('b', 3), 0, 'B');
  await settle();
  assert.deepEqual(ids(), ['b1', 'p', 'b2', 'b3', 'q']);
  assert.equal(local.index, 0, 'the album starts');
  assert.equal(local.from, 'B', 'Playing from: the album played');
  assert.deepEqual([lane('b1'), lane('p'), lane('b2'), lane('q')], [undefined, 'next', undefined, 'last'], 'p and q still added by hand, each in its lane');
  assert.notEqual(keptHere.id, id, 'a new queue');
  assert.equal(keptHere.list.length, kept + 1, 'A left behind as it stood');
});

test("PB.8 at an album's last track: X by Play next right after B1, Y by Add to queue after B", async () => {
  playQueue(album('a', 1), 0, 'A');
  enqueue([track('x', 100)], 'next');
  enqueue([track('y', 100)], 'last');
  await settle();
  assert.deepEqual(ids(), ['a1', 'x', 'y']);
  playQueue(album('b', 3), 0, 'B');
  await settle();
  assert.deepEqual(ids(), ['b1', 'x', 'b2', 'b3', 'y']);
});

test("PB.8: the sheet's Clear: the album alone", async () => {
  await playingWithAdded();
  playQueue(album('b', 3), 0, 'B', 0, false, false, true);
  await settle();
  assert.deepEqual(ids(), ['b1', 'b2', 'b3']);
});

test('PB.7: from its track 3: that track starts, the tracks before it left out (the history holds only what played)', async () => {
  playQueue(album('a', 2), 0, 'A');
  playQueue(album('b', 3), 2, 'B');
  await settle();
  assert.deepEqual(ids(), ['b3']);
  assert.equal(local.index, 0);
});

test('PB.2: shuffle-played, the album alone, mixed, its first starting', async () => {
  playQueue(album('a', 3), 0, 'A');
  playQueue(album('b', 6), 0, 'B', 0, true);
  await settle();
  assert.deepEqual(ids().toSorted(), ['b1', 'b2', 'b3', 'b4', 'b5', 'b6']);
  assert.equal(local.index, 0);
});

test("PB.1: Autoplay's tail goes with the queue it was for", async () => {
  playQueue([...album('a', 2), { ...track('x', 100), lane: 'autoplay' as const }], 0, 'A');
  playQueue(album('b', 1), 0, 'B');
  await settle();
  assert.ok(!ids().some((i) => i === 'x' || i.startsWith('a')), ids().join(' '));
  assert.equal(ids()[0], 'b1');
});

test('with nothing playing, the album is the queue', async () => {
  playQueue(album('b', 2), 0, 'B');
  await settle();
  assert.deepEqual(ids(), ['b1', 'b2']);
  assert.equal(local.index, 0);
});

test("PB.4: a row's tap plays the track now and keeps the queue, its own tracks its own", async () => {
  playQueue(album('a', 3), 0, 'A');
  await settle();
  playNow([track('c5', 100)]);
  await settle();
  assert.deepEqual(ids(), ['a1', 'c5', 'a2', 'a3']);
  assert.equal(local.queue[local.index].id, 'c5');
  assert.deepEqual([lane('a2'), lane('a3')], [undefined, undefined], "still A's: none added by hand");
  assert.equal(local.from, 'A', '"Playing from" stays');
});
