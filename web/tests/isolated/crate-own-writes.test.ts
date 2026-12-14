// 0.18.12 (the owner's crate item, trunk plans.md "For a point release"): the page's list of crates reads its own writes (a save,
// rename or delete puts its result in at once) and the newest answer wins. On 12-06 a list answered in 5.3 s landed after the save's
// own, and the new crate showed its id with no Edit. A crate the page cannot place shows no id. And a draft keeps its libraries left
// out and the rev its editor read, so an edited crate saves again. The real lib/crates on tests/harness/pageGlobals, Cratarr a fake.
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

type Asked = { method: string; path: string; body: unknown; answer: (v: unknown) => void };
const asked: Asked[] = [];
globalThis.fetch = ((input: RequestInfo | URL, init?: RequestInit) => {
  const url = new URL(String(input), 'http://cratarr.test');
  return new Promise<Response>((resolve) =>
    asked.push({
      method: init?.method ?? 'GET',
      path: url.pathname,
      body: typeof init?.body === 'string' ? JSON.parse(init.body) : null,
      answer: (v) => resolve(new Response(JSON.stringify(v), { status: 200, headers: { 'Content-Type': 'application/json' } })),
    }),
  );
}) as typeof fetch;

const lib = await import('../../src/lib/crates.svelte.ts');
const { crates, crateNameKnown, deleteOwnCrate, loadCrates, saveOwnCrate, startCrate, keptDraft, keepDraft, draftOf, resumable } = lib;
type Listed = NonNullable<typeof crates.list>[number];
const crate = (id: string, name: string) => ({ id, name, favourites: 'all', counts: { all: 1, only: 0, none: 1 }, permanent: false, image: false }) as Listed;
const flush = async () => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setImmediate(r));
};
/** The next question Cratarr is asked of this kind, once it is asked. */
async function next(method: string, path: string): Promise<Asked> {
  for (let i = 0; i < 50; i++) {
    const n = asked.findIndex((a) => a.method === method && a.path === path);
    if (n >= 0) return asked.splice(n, 1)[0];
    await flush();
  }
  throw new Error(`never asked: ${method} ${path}`);
}
const names = () => (crates.list ?? []).map((c) => `${c.id}:${c.name}`);

test('a save puts the new crate in at once, and a slower list asked before it never takes it out', async () => {
  asked.length = 0;
  crates.list = [crate('a', 'Alpha')];
  void loadCrates();
  const slow = await next('GET', '/api/crates');
  const saving = saveOwnCrate(null, 'Night Bus', [], []);
  (await next('POST', '/api/crates')).answer({ id: 'c-9', undo: null });
  await flush();
  assert.deepEqual(names(), ['a:Alpha', 'c-9:Night Bus'], 'at once: its own write, before any list says it');
  (await next('GET', '/api/crates')).answer([crate('a', 'Alpha'), crate('c-9', 'Night Bus')]);
  await saving;
  slow.answer([crate('a', 'Alpha')]);
  await flush();
  assert.deepEqual(names(), ['a:Alpha', 'c-9:Night Bus'], 'the 5.3 s answer, asked before the save, does not take it out');
  assert.equal(crateNameKnown('c-9'), 'Night Bus');
});

test("a list that does not know the save yet (the device's) keeps it, until a list says it", async () => {
  asked.length = 0;
  crates.list = [crate('a', 'Alpha')];
  const saving = saveOwnCrate(null, 'Glass Harbour', [], []);
  (await next('POST', '/api/crates')).answer({ id: 'c-10', undo: null });
  (await next('GET', '/api/crates')).answer([crate('a', 'Alpha')]);
  await saving;
  await flush();
  assert.deepEqual(names(), ['a:Alpha', 'c-10:Glass Harbour'], "a list from before it, as this device's copy is, keeps it");
  void loadCrates();
  (await next('GET', '/api/crates')).answer([crate('a', 'Alpha'), crate('c-10', 'Glass Harbour')]);
  await flush();
  void loadCrates();
  (await next('GET', '/api/crates')).answer([crate('a', 'Alpha')]);
  await flush();
  assert.deepEqual(names(), ['a:Alpha'], 'once a list has said it, the lists say again (gone elsewhere: gone)');
});

test('a rename shows at once and says the rev its editor read', async () => {
  asked.length = 0;
  crates.list = [crate('a', 'Alpha'), crate('b', 'Beta')];
  const saving = saveOwnCrate('b', 'Beta Max', [], [], 7);
  const put = await next('PUT', '/api/crates/b');
  assert.equal((put.body as { rev?: number }).rev, 7, 'its rev with the save');
  put.answer({ id: 'b', undo: null, rev: 8 });
  await flush();
  assert.deepEqual(names(), ['a:Alpha', 'b:Beta Max'], 'renamed at once');
  (await next('GET', '/api/crates')).answer([crate('a', 'Alpha'), crate('b', 'Beta Max')]);
  await saving;
});

test('a delete takes it out at once, and a list asked before it never brings it back', async () => {
  asked.length = 0;
  crates.list = [crate('a', 'Alpha'), crate('d', 'Doomed')];
  void loadCrates();
  const slow = await next('GET', '/api/crates');
  const deleting = deleteOwnCrate('d');
  (await next('DELETE', '/api/crates/d')).answer({ deleted: 'd', undo: null });
  await flush();
  assert.deepEqual(names(), ['a:Alpha'], 'at once');
  (await next('GET', '/api/crates')).answer([crate('a', 'Alpha')]);
  await deleting;
  slow.answer([crate('a', 'Alpha'), crate('d', 'Doomed')]);
  await flush();
  assert.deepEqual(names(), ['a:Alpha'], 'not back from an answer asked before the delete');
});

test('of two lists, the newest answer wins', async () => {
  asked.length = 0;
  crates.list = [];
  void loadCrates();
  const first = await next('GET', '/api/crates');
  void loadCrates();
  (await next('GET', '/api/crates')).answer([crate('a', 'Alpha 2')]);
  await flush();
  first.answer([crate('a', 'Alpha 1')]);
  await flush();
  assert.deepEqual(names(), ['a:Alpha 2']);
});

test('a crate the page cannot place shows no id', () => {
  crates.list = [crate('a', 'Alpha')];
  assert.equal(crateNameKnown('c-77'), null);
});

test('every draft keeps its libraries left out (none, where not said), and the rev its editor read', () => {
  startCrate('', [], { words: 'dub' });
  assert.deepEqual(keptDraft(null)?.off, [], 'words typed: no libraries left out');
  keepDraft('k', { name: 'Kept', conditions: [] } as Parameters<typeof keepDraft>[1]);
  assert.deepEqual(keptDraft('k')?.off, [], 'a draft kept before, without them');
  const d = draftOf({ name: 'X', conditions: [], rev: 4 } as Parameters<typeof draftOf>[0]);
  assert.deepEqual([d.off, d.rev], [[], 4]);
  assert.equal(resumable('k', { name: 'Kept', conditions: [], off: [] }), null, "an existing crate's draft without its rev opens the crate as it stands");
  assert.ok(resumable(null, { name: '', conditions: [], off: [] }), "a new crate's, always");
});
