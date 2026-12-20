// A track none of whose forms plays here is skipped with one error line naming it (docs/ui-conventions: a track this device
// cannot play; the repository audit of 2026-12-10, item 3). The element's error at the track's last form (here its only one:
// this stand-in takes FLAC in MP4 and no Opus) says "<track>: it could not be played.", as a track that could not be read
// does, and the next track plays; the line stays while that one plays. The queue's last stops there. Before, nothing
// happened: the track showed as playing with a still clock and no sound, no word was said, and the rest never played.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { audio, fromRest, player, runFor, settle, track } from '../harness/fakeStream.ts';

const { local, playQueue } = player;

beforeEach(fromRest);

test("the element's error at a track's last form: one line naming it, and the next track plays", async () => {
  playQueue([track('a', 30), track('b', 30), track('c', 30)]);
  await runFor(1);
  audio.dispatchEvent(new Event('error'));
  await settle();
  assert.equal(local.error, 'a: it could not be played.');
  await runFor(2);
  assert.equal(local.queue[local.index]?.id, 'b', 'the next track plays');
  assert.equal(local.paused, false);
  assert.equal(local.error, 'a: it could not be played.', 'the line stays while the one skipped to plays');
});

test("the queue's last track: its line, and the player stops there", async () => {
  playQueue([track('a', 30)]);
  await runFor(1);
  audio.dispatchEvent(new Event('error'));
  await settle();
  assert.equal(local.error, 'a: it could not be played.');
  assert.equal(local.paused, true, 'stopped, not shown as playing');
  assert.equal(local.starting, false, 'no starting mark left');
});
