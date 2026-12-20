// #6 (0.19.5, 2026-12-14): a crate page showed "Cratarr took too long to answer", and the server's log had no line of it for the
// hour after. A background request let go at its hard limit (RC01) is told to the server as the page's other shown errors are
// (SCENARIOS-LOG LOG.2, lib/pageLog): its words, the page and the part, and the address it waited for, its query left out (what
// was asked for is no part of a line). Red first on lib/api at a2642619d. The real modules, on tests/harness/pageGlobals.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

const { getQueueRequests, similarCrates, tookTooLong, TOO_LONG, watch } = await import('../../src/lib/api.ts');
const { reached } = await import('../../src/lib/reach.svelte.ts');

watch.afterMs = 20;
watch.probeMs = 20;
watch.silentMs = 200;
watch.mostMs = 300;

/** A Cratarr that answers its health and the page log at once, and nothing else ever: what the page log was sent. */
function busy() {
  const logged: { words: string; where: string }[] = [];
  globalThis.fetch = ((url: string, init?: RequestInit) =>
    new Promise<Response>((resolve, reject) => {
      init?.signal?.addEventListener('abort', () => reject(init.signal!.reason));
      if (url === '/api/health') resolve(new Response('{"status":"ok"}'));
      else if (url === '/api/log/page') {
        logged.push(JSON.parse(String(init?.body)));
        resolve(new Response(null, { status: 204 }));
      }
    })) as typeof fetch;
  return logged;
}

/** Until the page log was sent `n` lines, or a second has passed. */
async function until(logged: unknown[], n: number) {
  for (let i = 0; i < 100 && logged.length < n; i++) await new Promise((r) => setTimeout(r, 10));
}

test("#6: a background request let go at its limit is told to the server's log, with the address it waited for", { timeout: 5_000 }, async () => {
  reached();
  const logged = busy();
  await assert.rejects(similarCrates('c-17'), (e: unknown) => tookTooLong(e));
  await until(logged, 1);
  assert.equal(logged.length, 1, 'one line, as the page shows it');
  const [line] = logged;
  assert.ok(line.words.startsWith(TOO_LONG), `the words shown: ${line.words}`);
  assert.match(line.words, /GET \/api\/crates\/c-17\/similar/, 'the address it waited for');
  assert.match(line.words, /0\.3 s/, 'how long it waited');
  assert.match(line.where, / · Background request$/, `the page and the part: ${line.where}`);
});

test('#6: its query is left out of the line', { timeout: 5_000 }, async () => {
  reached();
  const logged = busy();
  await assert.rejects(getQueueRequests('Kitchen'), (e: unknown) => tookTooLong(e));
  await until(logged, 1);
  assert.equal(logged.length, 1);
  assert.match(logged[0].words, /GET \/api\/queue-requests\b/);
  assert.doesNotMatch(logged[0].words, /Kitchen|\?/, `no query: ${logged[0].words}`);
});
