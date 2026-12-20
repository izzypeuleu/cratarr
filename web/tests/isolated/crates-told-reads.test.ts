// A crate just made fills in without going away and back (0.19.9 fix 10): the server's `changed` {area: "crates"} reads the
// crate list again, once it has been read, never before. The real lib/crates and live channel (lib/events' emit, as though
// the server sent it), Cratarr stood in by what it was asked.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';
import '../harness/fakeIdb.ts';

const g = globalThis as Record<string, unknown>;
g.window = globalThis;
const every = setInterval;
g.setInterval = (...args: Parameters<typeof setInterval>) => every(...args).unref();
g.matchMedia = () => ({ matches: false, addEventListener() {} });
g.screen = { width: 1000, height: 800 };
g.MediaSource = { isTypeSupported: () => true };
Object.defineProperty(globalThis, 'navigator', { value: { onLine: true, serviceWorker: { addEventListener() {} } }, configurable: true });

let lists = 0;
globalThis.fetch = (async (url: string) => {
  if (new URL(String(url), 'http://cratarr.test').pathname === '/api/crates') lists++;
  return Response.json([]);
}) as typeof fetch;

const { emit } = await import('../../src/lib/events.svelte.ts');
const { crates, loadCrates } = await import('../../src/lib/crates.svelte.ts');
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

test('told the crates changed, the list is read again once it has been read; never before', async () => {
  emit('changed', { area: 'crates' });
  await sleep(400);
  assert.equal(lists, 0, 'not read yet: nothing to read again');
  await loadCrates();
  assert.ok(crates.list, 'read');
  const after = lists;
  emit('changed', { area: 'crates' });
  await sleep(1300);
  assert.equal(lists, after + 1, 'read again on it (reads a second apart at least: lib/dataChanges)');
});
