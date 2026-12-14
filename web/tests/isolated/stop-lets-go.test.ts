// A stop lets its music go (the owner, 2026-12-11): after a stop, nothing plays what was stopped, whatever asks for it next. The
// Away rule stopped a desktop app's player and a resume 30 s later played the stopped track again, unreported. lib/localPlayer,
// the real one, on tests/harness/fakeStream, whose element keeps its track when its address alone is taken away, as an
// element does (MDN, "Stopping the download of media").
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { audio, fromRest, player, runFor, settle, track } from '../harness/fakeStream.ts';

const { local, playQueue, playOnCommand, stop, togglePlay } = player;

beforeEach(fromRest);

/** `a` played 20 s in, then stopped. */
async function stopped() {
  playQueue([track('a', 200)]);
  await settle();
  await runFor(20);
  assert.ok(audio.heard(), 'heard playing');
  stop();
  await settle();
  assert.equal(local.index, -1, 'nothing queued');
}

test("a Play On resume after a stop plays nothing, and says so", async () => {
  await stopped();
  assert.equal(playOnCommand({ command: 'resume' }), false, 'nothing to play');
  await settle();
  assert.ok(audio.paused, 'the element stays paused');
  assert.equal(audio.heard(), null, 'nothing of the stopped track is held');
});

test('a toggle after a stop plays nothing', async () => {
  await stopped();
  togglePlay();
  await settle();
  assert.ok(audio.paused, 'the element stays paused');
  assert.equal(audio.heard(), null, 'nothing of the stopped track is held');
});
