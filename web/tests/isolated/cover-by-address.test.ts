// COU.21's page half: Change cover from an address (a candidate's or any https picture's) is a job now. The POST answers 202 with
// its task (`cover:al-N`), followed by its id until it ends: its `result` is the Answer whose `undo` Undo takes, its `error` the
// refusal's words, shown as sent. A refusal that needs no fetch is a 4xx at once, as before. Red first: setAlbumCover read the
// POST's body as the Answer.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

const { setAlbumCover, ApiError } = await import('../../src/lib/api.ts');
const { emit } = await import('../../src/lib/events.svelte.ts');

const task = (id: number, finished: number | null = null, error: string | null = null, result: unknown = null) => ({
  id,
  kind: 'cover:al-42',
  preview: false,
  started: 1,
  finished,
  step: finished === null ? { name: 'Fetching the picture', done: 0, total: null } : null,
  error,
  result,
});
const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
const PATH = '/api/albums/cratarr/al-42/covers';

/** The server stood in for: the POST's answer, and an empty task list while the page waits. */
function server(post: () => Response) {
  const asked: string[] = [];
  (globalThis as { fetch: unknown }).fetch = async (path: string, init?: { method?: string }) => {
    const key = `${init?.method ?? 'GET'} ${path}`;
    asked.push(key);
    if (path === '/api/tasks') return json(200, { tasks: [] });
    if (key === `POST ${PATH}`) return post();
    throw new Error(`nothing stood in for ${key}`);
  };
  return asked;
}
const settle = () => new Promise((r) => setTimeout(r, 0));

test("the cover's job is followed until it ends: its result is the Answer, whose undo Undo takes", async () => {
  server(() => json(202, { task: task(9) }));
  const got = setAlbumCover('cratarr', 'al-42', 'https://images.example.org/front.jpg');
  await settle();
  emit('task', task(9, 2, null, { result: null, undo: 'ch-5', rev: 3 }));
  assert.deepEqual(await got, { result: null, undo: 'ch-5', rev: 3 });
});

test("a job that ends refused says the server's words, as sent", async () => {
  server(() => json(202, { task: task(10) }));
  const got = setAlbumCover('cratarr', 'al-42', 'https://images.example.org/nf.jpg');
  await settle();
  emit('task', task(10, 2, 'https://images.example.org/nf.jpg: not a picture'));
  await assert.rejects(got, (e: unknown) => e instanceof ApiError && !e.generic && e.message === 'https://images.example.org/nf.jpg: not a picture');
});

test('a refusal that needs no fetch is a 4xx at once, its words kept', async () => {
  server(() => json(422, { error: 'Only an https address' }));
  await assert.rejects(setAlbumCover('cratarr', 'al-42', 'http://images.example.org/a.jpg'), (e: unknown) => e instanceof ApiError && e.message === 'Only an https address');
});
