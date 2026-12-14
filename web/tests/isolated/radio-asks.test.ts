import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, server, settle, track } from '../harness/fakeStream.ts';

// Radio on a played-on player (the owner, 2026-11-26: "it does not append at any moment, not after pressing next,
// not after re-queuing"). Each of the queue's own tracks gets its radio tracks right after it, however late the
// answer comes and however often the same album is played again.
const { local, playOnCommand } = player;
let asks = 0;
let slow = false;
const held: (() => void)[] = [];
const realFetch = globalThis.fetch;
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  if (String(input).includes('/api/radio/next')) {
    asks++;
    server.picks = [{ ...track(`r${asks}`, 100), lane: 'radio' }];
    if (slow) {
      const answer = realFetch(input, init);
      await new Promise<void>((go) => held.push(go));
      return answer;
    }
  }
  return realFetch(input, init);
}) as typeof fetch;

const album = () => ['a', 'b', 'c', 'd'].map((id) => track(id, 100));
const after = (id: string) => local.queue[local.queue.findIndex((t) => t.id === id && !t.lane) + 1]?.lane;
const answer = async () => {
  held.splice(0).forEach((go) => go());
  await settle();
};

beforeEach(async () => {
  await fromRest();
  asks = 0;
  slow = false;
  held.length = 0;
});

test('an answer that came after Next is asked for again when its track plays again', async () => {
  playOnCommand({ command: 'play', tracks: album(), index: 0 });
  await settle();
  slow = true;
  playOnCommand({ command: 'radio', on: true, by: 'track', count: 1 });
  await settle();
  playOnCommand({ command: 'next' });
  await settle();
  await answer();
  playOnCommand({ command: 'previous' });
  await settle();
  await answer();
  assert.equal(after('a'), 'radio');
});

test('the same album played again gets radio tracks from its first track on', async () => {
  playOnCommand({ command: 'play', tracks: album(), index: 0 });
  await settle();
  playOnCommand({ command: 'radio', on: true, by: 'track', count: 1 });
  await settle();
  playOnCommand({ command: 'next' });
  await settle();
  playOnCommand({ command: 'play', tracks: album(), index: 0 });
  await settle();
  assert.equal(after('a'), 'radio');
  // Next plays a's radio track, the next one b.
  playOnCommand({ command: 'next' });
  await settle();
  playOnCommand({ command: 'next' });
  await settle();
  assert.equal(after('b'), 'radio');
});
