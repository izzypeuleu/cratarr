import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, server, settle, track } from '../harness/fakeStream.ts';

// Radio's answer for the playing track stays its answer when the track's details came first (the repository audit of
// 2026-12-10, item 13): lib/output's lazy fill writes the playing entry anew with its name, its artist and its album, the
// same entry, so the answer is judged by the entry (by its place and id where it has none), as its mark is, never by the
// object it was asked for. Judged by the object, the answer was dropped, and nothing asked again until the track changed.
const { local, playOnCommand } = player;
let asks = 0;
const held: (() => void)[] = [];
const realFetch = globalThis.fetch;
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  if (String(input).includes('/api/radio/next')) {
    asks++;
    server.picks = [{ ...track(`r${asks}`, 100), lane: 'radio' }];
    const answer = realFetch(input, init);
    await new Promise<void>((go) => held.push(go));
    return answer;
  }
  return realFetch(input, init);
}) as typeof fetch;

const album = () => ['a', 'b', 'c', 'd'].map((id) => track(id, 100));
const after = (id: string) => local.queue[local.queue.findIndex((t) => t.id === id && !t.lane) + 1]?.lane;

beforeEach(async () => {
  await fromRest();
  asks = 0;
  held.length = 0;
});

test("the playing track's details read before Radio answers: its radio tracks still come right after it", async () => {
  playOnCommand({ command: 'play', tracks: album(), index: 0 });
  await settle();
  playOnCommand({ command: 'radio', on: true, by: 'track', count: 1 });
  await settle();
  assert.equal(asks, 1, 'Radio asked for the playing track');
  // lib/output's fill as the details come: the same entry, written anew with them.
  const i = local.index;
  local.queue[i] = { ...local.queue[i], name: 'A song', artist: 'An artist', album: 'An album' };
  await settle();
  held.splice(0).forEach((go) => go());
  await settle();
  assert.equal(after('a'), 'radio', 'the answer kept: its radio track right after the track');
  assert.equal(asks, 1, 'asked once');
});
