// The playing track's favourite asked for again after a lost ask (heart-read-again), where only that ask keeps failing and all else
// answers. A failed ask says Cratarr is out of reach, so the change log is owed a read, whose answer says it is reached: an ask made
// again at each answer went round with it, some sixty times in two seconds, until the page's loop guard held it. Asked again at the
// first answer, then after a wait that grows with each loss; it needs no other answer to come back once its own would.
import { beforeEach, mock, test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';
import '../harness/fakeIdb.ts';

const g = globalThis as Record<string, unknown>;
g.window = globalThis;
g.matchMedia = () => ({ matches: false, addEventListener() {} });
g.screen = { width: 1000, height: 800 };
Object.defineProperty(globalThis, 'navigator', {
  value: { onLine: true, storage: { persist: async () => true }, serviceWorker: { addEventListener() {} } },
  configurable: true,
});
localStorage.setItem('cratarr-who', '"ann"');
mock.timers.enable({ apis: ['setTimeout', 'setInterval', 'Date'], now: 1_000_000 });

/** Turns enough for what began to end: the fake store answers on the next one. */
const settle = async (turns = 20) => {
  for (let i = 0; i < turns; i++) await new Promise((go) => setImmediate(go));
};
/** Whether the favourite's ask is answered; all else always is. */
let answers = true;
let asks = 0;
let logReads = 0;
// Each answer takes its turns, as over a network: the change log is asked for before the favourite's ask has failed.
globalThis.fetch = (async (input: string) => {
  await settle(10);
  const url = String(input);
  if (url.startsWith('/api/track/')) {
    asks++;
    if (!answers) throw new TypeError('Failed to fetch');
    return new Response(JSON.stringify({ addable: true, album_id: null, favorite: true, playlists: [], info: null }));
  }
  if (url.startsWith('/api/changes')) {
    logReads++;
    return new Response(JSON.stringify({ rev: 1, changes: [], more: false }));
  }
  if (url.startsWith('/api/capabilities')) return new Response(JSON.stringify({ capabilities: ['changes'], version: '1' }));
  if (url.startsWith('/api/index')) return new Response(null, { status: 204 });
  return new Response('{}', { headers: { 'content-type': 'application/json' } });
}) as typeof fetch;
/** What the loop guard said. */
const held: string[] = [];
console.error = (...said: unknown[]) => void held.push(said.join(' '));

const { reached } = await import('../../src/lib/reach.svelte.ts');
const { loadCapabilities } = await import('../../src/lib/capabilities.svelte.ts');
await import('../../src/lib/changes.svelte.ts');
const { followTrack, localState } = await import('../../src/lib/player/localState.svelte.ts');

/** `ms` go by, Cratarr answering something every half second (or nothing). */
const passes = async (ms: number, answering = true) => {
  for (let t = 0; t < ms; t += 500) {
    mock.timers.tick(500);
    if (answering) reached();
    await settle(30);
  }
};
let n = 0;
const plays = () => followTrack({ source: 'cratarr', id: `tr-${++n}` });

await loadCapabilities();
reached();
await settle(60);

beforeEach(async () => {
  answers = true;
  followTrack(undefined);
  await passes(11_000);
  asks = logReads = held.length = 0;
});

test('an ask that keeps failing goes round with no other read: one more at the next answer, then none before its wait', async () => {
  answers = false;
  plays();
  await settle(30);
  reached();
  await settle(400);
  assert.equal(asks, 2, 'the ask, and the one at the first answer');
  assert.ok(logReads <= 2, `the change log read ${logReads} times`);
});

test('its waits grow: a few asks a minute at most, however often Cratarr answers, and the loop guard never holds it', async () => {
  answers = false;
  plays();
  await passes(60_000);
  assert.ok(asks >= 4 && asks <= 8, `asked ${asks} times in the first minute`);
  asks = 0;
  await passes(300_000);
  assert.ok(asks >= 4 && asks <= 6, `asked ${asks} times in the five minutes after`);
  assert.deepEqual(held, []);
});

test('answered again, it is read once its wait is over, with no other answer needed', async () => {
  answers = false;
  plays();
  await passes(20_000);
  answers = true;
  reached();
  await passes(60_000, false);
  assert.equal(localState.view?.favorite, true);
  assert.equal(localState.lost, false);
});

test("another track's ask waits for none of the track's before", async () => {
  answers = false;
  plays();
  await passes(60_000);
  asks = 0;
  plays();
  await settle(30);
  reached();
  await settle(30);
  assert.equal(asks, 2, 'its own ask, and one at the first answer');
  answers = true;
  asks = 0;
  plays();
  await passes(120_000);
  assert.equal(asks, 1, 'the ones owed for the tracks before are not made');
});
