// SCENARIOS-PB PB.11 and PB.14 (the owner, 2026-12-17 and 2026-12-18): a row's tap of a track already in the queue moves the
// queue to it rather than taking a copy, and the queue's past only grows: a played track tapped, by a row or in the queue
// sheet, plays again as a new entry. Back still steps back. The real player on tests/harness/fakeStream, through rules.wasm's
// play_queued and jump_place (rebuilt at batch assembly: until then these are red).
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, settle, track } from '../harness/fakeStream.ts';

const { enqueue, jump, local, playNow, playQueue, previous } = player;
const tapQueue = (player as unknown as { tapQueue?: (index: number) => void }).tapQueue;
beforeEach(fromRest);

const ids = () => local.queue.map((t) => t.id);
const playing = () => local.queue[local.index]?.id;
const album = (name: string, n: number) => Array.from({ length: n }, (_, i) => track(`${name}${i + 1}`, 100));
const A = (...n: number[]) => n.map((i) => `a${i}`);

/** Record A of ten, its third track playing: A1 and A2 played. */
async function third() {
  playQueue(album('a', 10), 0, 'A');
  await settle();
  jump(1);
  await settle();
  jump(2);
  await settle();
  assert.equal(playing(), 'a3');
}

test('PB.11a: a row tapped ahead starts where it is; what lay between goes; "Playing from" stays', async () => {
  await third();
  playNow([track('a7', 100)]);
  await settle();
  assert.deepEqual(ids(), A(1, 2, 3, 7, 8, 9, 10));
  assert.equal(playing(), 'a7');
  assert.equal(local.index, 3);
  assert.equal(local.from, 'A');
});

test('PB.11c: a played track tapped plays again as a new entry, the past as it played', async () => {
  await third();
  playNow([track('a1', 100)]);
  await settle();
  assert.deepEqual(ids(), A(1, 2, 3, 1, 4, 5, 6, 7, 8, 9, 10));
  assert.equal(local.index, 3, 'the new A1 plays');
  assert.equal(local.queue[3].lane, undefined, "the queue's own, not added by hand");
});

test('PB.11d: the playing track tapped starts again in its place', async () => {
  await third();
  playNow([track('a3', 100)]);
  await settle();
  assert.deepEqual(ids(), A(1, 2, 3, 4, 5, 6, 7, 8, 9, 10));
  assert.equal(local.index, 2);
});

test('PB.11i: tracks added by hand between are kept where they would go now', async () => {
  await third();
  enqueue([track('x', 100)], 'next');
  enqueue([track('y', 100)], 'last');
  await settle();
  playNow([track('a7', 100)]);
  await settle();
  assert.deepEqual(ids(), [...A(1, 2, 3, 7), 'x', ...A(8, 9, 10), 'y']);
  assert.equal(playing(), 'a7');
});

test("PB.4: a track not queued goes in after the playing one as the queue's own, not added by hand", async () => {
  await third();
  playNow([track('c5', 100)]);
  await settle();
  assert.deepEqual(ids(), [...A(1, 2, 3), 'c5', ...A(4, 5, 6, 7, 8, 9, 10)]);
  assert.equal(local.queue[3].lane, undefined);
});

test("PB.14: the queue sheet's tap of a played entry plays it again as a new entry; one to come jumps as before", async () => {
  assert.equal(typeof tapQueue, 'function', "the queue sheet's tap: localPlayer's tapQueue");
  await third();
  tapQueue!(0);
  await settle();
  assert.deepEqual(ids(), A(1, 2, 3, 1, 4, 5, 6, 7, 8, 9, 10));
  assert.equal(local.index, 3);
  await fromRest();
  await third();
  tapQueue!(6);
  await settle();
  assert.deepEqual(ids(), A(1, 2, 3, 7, 4, 5, 6, 8, 9, 10), 'HP2: moved right after the playing one, the rest to come');
  assert.equal(local.index, 3);
});

test('PB.14: Back still steps back through the queue', async () => {
  await third();
  previous();
  await settle();
  assert.deepEqual(ids(), A(1, 2, 3, 4, 5, 6, 7, 8, 9, 10));
  assert.equal(playing(), 'a2');
});
