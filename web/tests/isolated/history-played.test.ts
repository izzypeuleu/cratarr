// The queue's history holds only what played (decision 0033, amended; SCENARIOS-HP HP1, HP2, HP3, HP7): the tracks before
// the playing one played. The real player on tests/harness/fakeStream, placing through rules.wasm (play_replace, jump_place).
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, settle, track } from '../harness/fakeStream.ts';

const { jump, local, move, playQueue, tapQueue } = player;
beforeEach(fromRest);

const ids = () => local.queue.map((t) => t.id);
const playing = () => local.queue[local.index]?.id;
const album = (name: string, n: number) => Array.from({ length: n }, (_, i) => track(`${name}${i + 1}`, 100));

test('HP1: played from its fourth track with nothing playing, the album goes in from there on', async () => {
  playQueue(album('t', 6), 3, 'A');
  await settle();
  assert.deepEqual(ids(), ['t4', 't5', 't6']);
  assert.equal(local.index, 0);
});

test('HP1: played from its third track over a queue that plays, the tracks before it are left out (SCENARIOS-PB PB.7)', async () => {
  playQueue(album('t', 2), 0, 'A');
  playQueue(album('b', 3), 2, 'B');
  await settle();
  assert.deepEqual(ids(), ['b3'], 'a new queue: the one that played is in the list');
  assert.equal(playing(), 'b3');
});

test('HP7: a queue moved here keeps its history as played', async () => {
  playQueue(album('w', 5), 3, 'W', 0, false, true);
  await settle();
  assert.deepEqual(ids(), ['w1', 'w2', 'w3', 'w4', 'w5']);
  assert.equal(local.index, 3);
});

test('HP2: a tap on a later track plays it now, the tracks it passes stay to come in their order', async () => {
  playQueue(album('w', 5), 0, 'W');
  await settle();
  tapQueue(3);
  await settle();
  assert.deepEqual(ids(), ['w1', 'w4', 'w2', 'w3', 'w5']);
  assert.equal(playing(), 'w4');
});

test('HP2, HP3: the next one and Back play where they are', async () => {
  playQueue(album('w', 4), 0, 'W');
  await settle();
  jump(1);
  await settle();
  jump(0);
  await settle();
  assert.deepEqual(ids(), ['w1', 'w2', 'w3', 'w4']);
  assert.equal(playing(), 'w1');
});

test('HP4: a move into the history goes to the first place to come; a played track does not move', async () => {
  playQueue(album('w', 4), 0, 'W');
  await settle();
  jump(1);
  await settle();
  move(3, 0);
  assert.deepEqual(ids(), ['w1', 'w2', 'w4', 'w3']);
  move(0, 3);
  assert.deepEqual(ids(), ['w1', 'w2', 'w4', 'w3']);
  assert.equal(playing(), 'w2');
});
