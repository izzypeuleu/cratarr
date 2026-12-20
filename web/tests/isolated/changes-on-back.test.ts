// What changed while the page was away is read as Cratarr answers again (decision 0087: "on every reconnect"; the
// repository audit of 2026-12-10, item 6), never after every answer: lib/reach's whenReached runs at each one, and a page
// opening a panel makes about ten reads, each of which read the change log again, doubling the requests on a slow server's
// busiest minute. The log is read at the page's first answers until read once, and at the first answer after Cratarr was
// out of reach. lib/changes, the real one, in a stand-in for a browser.
import { test } from 'node:test';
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
// The page's pollers and first look keep no test waiting past its end.
for (const name of ['setTimeout', 'setInterval'] as const) {
  const real = globalThis[name] as (...args: unknown[]) => { unref(): unknown };
  g[name] = (...args: unknown[]) => real(...args).unref();
}

/** How many times the change log was read. */
let reads = 0;
globalThis.fetch = (async (input: string) => {
  const url = String(input);
  if (url.startsWith('/api/changes')) {
    reads++;
    return new Response(JSON.stringify({ rev: 1, changes: [], more: false }));
  }
  if (url.startsWith('/api/capabilities')) return new Response(JSON.stringify({ capabilities: ['changes'], version: '1' }));
  if (url.startsWith('/api/index')) return new Response(null, { status: 204 });
  return new Response('{}', { headers: { 'content-type': 'application/json' } });
}) as typeof fetch;

const { reached, unreached } = await import('../../src/lib/reach.svelte.ts');
const { loadCapabilities } = await import('../../src/lib/capabilities.svelte.ts');
await import('../../src/lib/changes.svelte.ts');
/** Turns enough for what began to end: the fake store answers on the next one. */
const settle = async () => {
  for (let i = 0; i < 20; i++) await new Promise((go) => setImmediate(go));
};

test('the change log is read at the first answers until read once, and again only as Cratarr answers after being away', async () => {
  await loadCapabilities();
  await settle();
  reached();
  await settle();
  const once = reads;
  assert.ok(once >= 1, 'read as the page first reaches Cratarr');
  for (let i = 0; i < 10; i++) {
    reached();
    await settle();
  }
  assert.equal(reads, once, 'ten answers more: the log not read again');
  unreached();
  reached();
  await settle();
  assert.equal(reads, once + 1, 'Cratarr answering after being out of reach: the log read');
});
