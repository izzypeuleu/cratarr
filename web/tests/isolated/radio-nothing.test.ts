import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, settle, track } from '../harness/fakeStream.ts';

// SCENARIOS-RD1 RD1.2 (and Autoplay, Q-RD1-3): an empty answer for the playing own track says so, once: one amber toast in the
// owner's words, one `playback` warning with the server's why, and the track not asked again while it plays (a seek, a queue
// change); the next own track is asked once in its turn. Red first: the empty answer is dropped silently.
const { local, playOnCommand } = player;
const { toast } = await import('../../src/lib/toast.svelte.ts');
const { logLines } = await import('../../src/lib/deviceLog.ts');
let asks = 0;
const realFetch = globalThis.fetch;
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  if (String(input).includes('/api/radio/next')) {
    asks++;
    return new Response(JSON.stringify({ tracks: [], why: 'all_queued' }), { status: 200, headers: { 'content-type': 'application/json' } });
  }
  return realFetch(input, init);
}) as typeof fetch;

const album = () => ['a', 'b', 'c', 'd'].map((id) => track(id, 100));
const said = (what: string) => logLines.filter((l) => l.area === 'playback' && l.what === what);

beforeEach(async () => {
  await fromRest();
  asks = 0;
  logLines.length = 0;
  toast.dismiss();
});

test("Radio says once when it finds nothing like the playing track, and doesn't ask again while it plays", async () => {
  playOnCommand({ command: 'play', tracks: album(), index: 0 });
  await settle();
  playOnCommand({ command: 'radio', on: true, by: 'artist', count: 1 });
  await settle();
  assert.equal(asks, 1, 'a is asked once');
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Radio found nothing like this track', 'warn']);
  const lines = said('radio found nothing');
  assert.equal(lines.length, 1, 'one log line');
  assert.deepEqual([lines[0].level, lines[0].fields.track, lines[0].fields.by, lines[0].fields.count, lines[0].fields.why], ['warn', 'a', 'artist', 1, 'all_queued']);
  // A seek and a queue change while a plays: nothing more asked, nothing more said.
  playOnCommand({ command: 'seek', position_ms: 20_000 });
  playOnCommand({ command: 'add', tracks: [track('x', 100)] });
  await settle();
  assert.equal(asks, 1, 'not asked again for a');
  assert.equal(said('radio found nothing').length, 1);
  assert.equal(local.queue.filter((t) => t.lane === 'radio').length, 0, 'no radio lane shown');
  // The next own track: asked once in its turn, said once.
  playOnCommand({ command: 'next' });
  await settle();
  assert.equal(asks, 2, 'b asked once');
  assert.equal(said('radio found nothing').length, 2);
});

test('Autoplay says once when it finds nothing more, and doesn\'t ask again while the same track plays', async () => {
  playOnCommand({ command: 'play', tracks: [track('a', 100)], index: 0 });
  await settle();
  playOnCommand({ command: 'autoplay', mode: 'similar' });
  await settle();
  assert.equal(asks, 1, 'asked once');
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Autoplay found nothing more like this', 'warn']);
  const lines = said('autoplay found nothing');
  assert.equal(lines.length, 1);
  assert.deepEqual([lines[0].level, lines[0].fields.why], ['warn', 'all_queued']);
  playOnCommand({ command: 'seek', position_ms: 20_000 });
  await settle();
  assert.equal(asks, 1, 'not asked again while a plays');
});
