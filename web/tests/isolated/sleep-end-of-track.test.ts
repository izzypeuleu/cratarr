// The sleep timer's end of the track (the repository audit of 2026-12-10, item 9): the music pauses as the playing track
// ends by itself, never as it is left by hand. It paused at any change of the playing track (Next mid-track, a queue row,
// Play now, an album played), so the track moved to started and stopped at once. The owner's rule (2026-12-16, by
// question): a move by hand keeps the timer, which pauses at the end of the track then playing; only a natural end fires
// it. Here the rule (lib/player/sleepTimer), the player's count of the tracks that ended by themselves (lib/localPlayer, the
// real one, on tests/harness/fakeStream), and the timer watching that count, not the playing track (lib/sleep).
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fromRest, player, runFor, settle, track } from '../harness/fakeStream.ts';

const { local, next, playNow, playQueue, previous, setRepeat, tapQueue } = player;
type Playing = { index: number; ends: number; left: number | null; winding: boolean };
const timer = (await import('../../src/lib/player/sleepTimer.ts')) as { endOfTrack?: (was: Playing, now: Playing) => boolean };
/** The stream as the rule sees it: its track, the ends counted, the seconds left, a wind under way. */
const at = (index: number, ends: number, left: number | null, winding = false): Playing => ({ index, ends, left, winding });
const ends = () => (local as { ends?: number }).ends;
const shown = () => local.queue[local.index]?.id ?? null;

async function plays(...tracks: ReturnType<typeof track>[]) {
  playQueue(tracks);
  await settle();
}
/** A move by hand, and the time it takes. */
async function by(move: () => void) {
  move();
  await settle();
  await runFor(1);
}

beforeEach(fromRest);

test('the end of the track: a track that ended by itself, or the last quarter second of one at its own pace', () => {
  const { endOfTrack } = timer;
  assert.ok(endOfTrack, 'lib/player/sleepTimer: the rule for the end of the track');
  // Moves by hand: another track, no end.
  assert.equal(endOfTrack(at(0, 0, 120), at(1, 0, 200)), false, 'Next mid-track');
  assert.equal(endOfTrack(at(3, 0, 238), at(2, 0, 240)), false, 'Previous');
  assert.equal(endOfTrack(at(3, 0, 30), at(7, 0, 180)), false, 'a queue row');
  assert.equal(endOfTrack(at(2, 0, 60), at(3, 0, 300)), false, 'Play now');
  assert.equal(endOfTrack(at(5, 2, 90), at(0, 2, 210)), false, 'an album played');
  // Next's fast-forward (Start and stop's winds): the tape winds to the end, then the next track comes by hand.
  assert.equal(endOfTrack(at(0, 0, 3, true), at(0, 0, 0.1, true)), false, "Next's fast-forward nearing the end");
  assert.equal(endOfTrack(at(0, 0, 0.1, true), at(1, 0, -0.2)), false, 'its landing on the next track');
  // Ends: the stream went on by itself, repeat one began its track again, the queue's last ended, its last quarter second.
  assert.equal(endOfTrack(at(0, 0, 0.4), at(1, 1, 239.8)), true, 'the next track, by itself');
  assert.equal(endOfTrack(at(0, 0, 0.3), at(0, 1, 240)), true, 'repeat one');
  assert.equal(endOfTrack(at(4, 0, 0.3), at(4, 1, 0)), true, "the queue's last");
  assert.equal(endOfTrack(at(0, 0, 1), at(0, 0, 0.2)), true, 'its last quarter second');
  assert.equal(endOfTrack(at(0, 0, null), at(0, 0, null)), false, 'a track of no known length, playing');
});

test('the player counts each track that ended by itself, and none left by hand', async () => {
  assert.equal(typeof ends(), 'number', 'lib/localPlayer: the tracks that ended by themselves, counted');
  await plays(track('a', 20), track('b', 20), track('c', 20), track('d', 20));
  const before = ends()!;
  await runFor(3);
  await by(next);
  assert.equal(shown(), 'b', 'Next');
  await by(() => tapQueue(3));
  assert.equal(shown(), 'd', 'a queue row');
  await by(previous);
  assert.equal(shown(), 'b', 'Previous: the track before it, the row having put d right after b');
  await by(() => playNow([track('x', 20)]));
  assert.equal(shown(), 'x', 'Play now');
  assert.equal(ends(), before, 'Next, a queue row, Previous, Play now: no end');
  await runFor(20);
  assert.notEqual(shown(), 'x', 'x played out into the next by itself');
  assert.equal(ends(), before + 1, 'x ended by itself');
});

test("the queue's last track ending is an end of it", async () => {
  await plays(track('a', 10));
  const before = ends()!;
  await runFor(12);
  assert.equal(ends(), before + 1);
});

test('repeat one beginning its track again is an end of it, there and on the queue\'s last', async () => {
  await plays(track('a', 45), track('b', 30));
  setRepeat('one');
  const before = ends()!;
  await runFor(50);
  assert.equal(shown(), 'a', 'a again');
  assert.equal(ends(), before + 1, 'its end counted, another track after it');
  await by(next);
  assert.equal(shown(), 'b');
  await runFor(31);
  assert.equal(shown(), 'b', 'b again');
  assert.equal(ends(), before + 2, "its end counted, the queue's last");
});

test("the timer pauses by the rule on the player's count, never by a change of the playing track", () => {
  const sleep = readFileSync(new URL('../../src/lib/sleep.svelte.ts', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.doesNotMatch(sleep, /now !== index/, 'any change of the playing track taken as its end');
  assert.match(sleep, /endOfTrack\(was, now\)/, 'the rule, on what the timer saw and sees');
  assert.match(sleep, /ends: local\.ends/, "the player's count of the tracks that ended by themselves");
});
