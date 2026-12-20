// #7 (0.19.5, 2026-12-14: Start radio, "Only this artist", on a player driven through Play On, played one track and left the
// queue as it was). The owner's rule, by question: every radio replaces the queue. A new queue of the radio's tracks, nothing of
// the one it leaves carried in (tracks added by hand neither), no Keep / Clear sheet and no "Always" choice; the queue left kept
// as every Play leaves it, with the short Undo; and the radio keeps to what it stays inside (`within`) and its seed as long as it
// runs, so Autoplay's next ask carries them. On a player driven through Play On, the page tells it Autoplay first and waits for
// its answer, then the queue: sent at once, the two raced, and a queue that came first lost its radio's tracks ahead to the
// Autoplay that followed (another `within`: what Autoplay chose before makes way). Red first at a2642619d. The real player on
// tests/harness/fakeStream; the radio started through the page's port where its notice is asked about, else the player's own.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, server, settle, track } from '../harness/fakeStream.ts';
import type { Within } from '../../src/lib/generated/Within.ts';

const { enqueue, keptHere, local, playQueue } = player;
const port = await import('../../src/lib/player/port.svelte.ts');
const { prefs } = await import('../../src/lib/prefs.svelte.ts');
const { toast } = await import('../../src/lib/toast.svelte.ts');
const { addedAsk } = await import('../../src/lib/addedAsk.svelte.ts');

const ARTIST: Within = { kind: 'artist', source: 'cratarr', name: 'Glass Harbour' };
const HOW = { mode: 'similar' as const, albums: false };

/** Radio's and Autoplay's asks, as sent; the commands a driven player was sent, in order; and an Autoplay command's answer held
 *  until `release`, where `hold` says. */
const asks: Record<string, unknown>[] = [];
const sent: Record<string, unknown>[] = [];
let hold = false;
let release = () => {};
const streamed = globalThis.fetch;
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  const url = new URL(String(input), 'http://cratarr.test');
  if (url.pathname === '/api/radio/next') asks.push(JSON.parse(String(init?.body)));
  if (url.pathname === '/api/players/Kitchen/command') {
    const command = JSON.parse(String(init?.body));
    sent.push(command);
    if (hold && command.command === 'autoplay') await new Promise<void>((go) => (release = go));
    return new Response(null, { status: 204 });
  }
  return streamed(input, init);
}) as typeof fetch;

const ids = () => local.queue.map((t) => t.id);
const list = (name: string, n: number) => Array.from({ length: n }, (_, i) => track(`${name}${i + 1}`, 100));

beforeEach(async () => {
  player.drive(null);
  await fromRest();
  addedAsk.value = null;
  prefs.addedOnPlay = 'ask';
  toast.dismiss();
  asks.length = 0;
  sent.length = 0;
  hold = false;
});

test('#7 on this page: a radio over a queue that plays is a new queue of its tracks, nothing carried in, no sheet, the Undo', async () => {
  playQueue(list('a', 3), 0, 'A');
  enqueue([track('h', 100)], 'next');
  await settle();
  const before = { id: keptHere.id, ids: ids(), index: local.index, from: local.from };
  // The account's "Always keep" is a Play's; a radio never keeps.
  prefs.addedOnPlay = 'keep';
  server.picks = list('r', 5);
  await port.playRadio(['a1'], 'Glass Harbour', ARTIST, HOW);
  await settle();
  assert.deepEqual(ids(), ['r1', 'r2', 'r3', 'r4', 'r5'], "the radio's five, the track added by hand not carried in");
  assert.equal(local.index, 0);
  assert.equal(addedAsk.value, null, 'no sheet');
  assert.equal(local.from, 'Glass Harbour');
  assert.equal(toast.current?.text, 'New queue');
  assert.equal(toast.current?.act?.label, 'Undo');
  toast.current!.act!.run();
  await settle();
  assert.deepEqual({ id: keptHere.id, ids: ids(), index: local.index, from: local.from }, before, 'the queue left, as it stood');
});

test("#7 on this page: the radio keeps to its artist and seed, and Autoplay's next ask carries them", async () => {
  playQueue(list('a', 3), 0, 'A');
  await settle();
  server.picks = list('r', 5);
  await player.startRadio(['a1'], 'Glass Harbour', ARTIST, HOW);
  await settle();
  assert.deepEqual(local.autoplay?.within, ARTIST, 'it keeps to its artist');
  assert.deepEqual(local.autoplay?.seed, ['a1']);
  asks.length = 0;
  server.picks = list('s', 5);
  player.next();
  player.next();
  await settle();
  assert.equal(asks.length, 1, "Autoplay's next ask, two tracks left ahead");
  assert.deepEqual(asks[0].within, ARTIST, 'its artist still');
  assert.deepEqual(asks[0].seed, ['a1'], 'its seed still');
});

test('#7 on a player driven through Play On: Autoplay told first and answered, then the five as a new queue, cleared', async () => {
  player.drive('Kitchen');
  player.reportedBy({ queue: list('a', 3), index: 0, positionMs: 1000, durationMs: 100_000, paused: false });
  await settle();
  hold = true;
  server.picks = list('r', 5);
  const started = player.startRadio(['a1'], 'Glass Harbour', ARTIST, HOW);
  await settle();
  assert.deepEqual(sent.map((c) => c.command), ['autoplay'], "the queue waits for Autoplay's answer");
  assert.equal((sent[0].within as { kind?: string } | null)?.kind, 'artist', 'Autoplay keeps to the artist');
  assert.deepEqual(sent[0].seed, ['a1']);
  release();
  await started;
  await settle();
  assert.deepEqual(sent.map((c) => c.command), ['autoplay', 'play'], 'then the queue, and no Autoplay after it');
  assert.deepEqual((sent[1].tracks as { id: string }[]).map((t) => t.id), ['r1', 'r2', 'r3', 'r4', 'r5'], 'five, not one');
  assert.equal(sent[1].clear, true, 'nothing of the queue it leaves carried in');
  assert.equal(addedAsk.value, null, 'no sheet');
});
