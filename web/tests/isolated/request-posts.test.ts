// A request's posts (0.19.9): Accept where it arrived short (K7), and Ask Lidarr again; the real lib/api, Cratarr stood in.
// Only here does lib/api load (tests/harness/pageGlobals: its ApiError declares its fields in its constructor, which Node's
// stripping refuses). Each test puts fetch back, whatever happens.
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

const api = await import('../../src/lib/api.ts');

/** `go` with Cratarr answering `body` to every ask, what it was asked kept; fetch put back after, always. */
async function standIn(body: unknown, go: () => Promise<void>) {
  const asked: { url: string; method?: string }[] = [];
  const was = globalThis.fetch;
  globalThis.fetch = (async (input: string, init?: RequestInit) => {
    asked.push({ url: new URL(String(input), 'http://cratarr.test').pathname, method: init?.method });
    return Response.json(body);
  }) as typeof fetch;
  try {
    await go();
  } finally {
    globalThis.fetch = was;
  }
  return asked;
}

test("Accept posts once to the request's accept and gives back its answer's undo", async () => {
  let answer: unknown;
  const asked = await standIn({ undo: 'qu:7:1' }, async () => void (answer = await api.acceptShort(7)));
  assert.deepEqual(answer, { undo: 'qu:7:1' });
  assert.deepEqual(asked, [{ url: '/api/requests/7/accept', method: 'POST' }]);
});

test("Ask Lidarr again posts once to the request's ask-lidarr and gives back the request as it now is", async () => {
  let answer: { line?: string } | undefined;
  const asked = await standIn({ id: 7, line: 'Handed to Lidarr' }, async () => void (answer = await api.askLidarrAgain(7)));
  assert.equal(answer?.line, 'Handed to Lidarr');
  assert.deepEqual(asked, [{ url: '/api/requests/7/ask-lidarr', method: 'POST' }]);
});
