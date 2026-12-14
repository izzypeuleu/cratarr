// Play is play now (decision 0033, amended; SCENARIOS PN1–PN5, O1, O2): an album's Play goes in right after the playing track
// and starts, in the same queue; what was to come stays after it, its album's own tracks turned added by hand; "Playing from"
// is the album played now. The real player on tests/harness/fakeStream, placing through rules.wasm's play_now.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, settle, track } from '../harness/fakeStream.ts';

const { enqueue, keptHere, local, playQueue } = player;
beforeEach(fromRest);

const ids = () => local.queue.map((t) => t.id);
const lane = (id: string) => local.queue.find((t) => t.id === id)?.lane;
const album = (name: string, n: number) => Array.from({ length: n }, (_, i) => track(`${name}${i + 1}`, 100));

test('PN1: an album played keeps the queue: in right after the playing track, all that was to come after it', async () => {
  playQueue(album('a', 4), 0, 'A');
  enqueue([track('p', 100)], 'next');
  enqueue([track('q', 100)], 'last');
  await settle();
  const [id, kept] = [keptHere.id, keptHere.list.length];
  playQueue(album('b', 3), 0, 'B');
  await settle();
  assert.deepEqual(ids(), ['a1', 'b1', 'b2', 'b3', 'p', 'a2', 'a3', 'a4', 'q']);
  assert.equal(local.queue[local.index].id, 'b1', 'the album starts');
  assert.equal(local.from, 'B', 'Playing from: the album played now');
  assert.deepEqual([lane('b1'), lane('a2'), lane('a4'), lane('p'), lane('q')], [undefined, 'next', 'next', 'next', 'next'], "A's rest is added by hand now (O1)");
  assert.deepEqual([keptHere.id, keptHere.list.length], [id, kept], 'the same queue goes on: nothing left behind');
});

test('from its track 3: that track starts, the tracks before it left out (the history holds only what played)', async () => {
  playQueue(album('a', 2), 0, 'A');
  playQueue(album('b', 3), 2, 'B');
  await settle();
  assert.deepEqual(ids(), ['a1', 'b3', 'a2']);
  assert.equal(local.queue[local.index].id, 'b3');
});

test('O2: shuffle-played, the album goes in mixed and starts; what was to come stays after it in order', async () => {
  playQueue(album('a', 3), 0, 'A');
  playQueue(album('b', 6), 0, 'B', 0, true);
  await settle();
  assert.equal(ids()[0], 'a1');
  assert.deepEqual(ids().slice(1, 7).toSorted(), ['b1', 'b2', 'b3', 'b4', 'b5', 'b6']);
  assert.deepEqual(ids().slice(7), ['a2', 'a3']);
  assert.equal(local.index, 1);
});

test("Autoplay's tail goes: it chooses again from the album played now", async () => {
  playQueue([...album('a', 2), { ...track('x', 100), lane: 'autoplay' as const }], 0, 'A');
  playQueue(album('b', 1), 0, 'B');
  await settle();
  assert.deepEqual(ids().filter((i) => i !== 'b1').slice(0, 2), ['a1', 'a2']);
  assert.ok(!ids().includes('x'));
});

test('PN3: with nothing playing, the album is the queue', async () => {
  playQueue(album('b', 2), 0, 'B');
  await settle();
  assert.deepEqual(ids(), ['b1', 'b2']);
  assert.equal(local.index, 0);
});
