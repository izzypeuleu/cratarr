// Saving an edited crate says the rev its editor read (SCENARIOS-CS; SCENARIOS-DC1b CT6, T-DC1b-19): the real lib/api and lib/crates,
// Cratarr stood in by what it was asked and what it answers.
import { beforeEach, test } from 'node:test';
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

let asked: { url: string; method: string; body: Record<string, unknown> }[] = [];
let answer: () => Response = () => Response.json({ id: 'cr-1', undo: 'u1', rev: 42 });
globalThis.fetch = (async (url: string, init?: RequestInit) => {
  asked.push({ url: String(url), method: init?.method ?? 'GET', body: JSON.parse(String(init?.body ?? '{}')) });
  return answer();
}) as typeof fetch;

const { createCrate, updateCrate, ApiError } = await import('../../src/lib/api.ts');
const { draftOf, resumable } = await import('../../src/lib/crates.svelte.ts');

beforeEach(() => {
  asked = [];
  answer = () => Response.json({ id: 'cr-1', undo: 'u1', rev: 42 });
});

const opened = { id: 'cr-1', name: 'Dub', conditions: [], off: ['cratarr/IN'], rev: 41 };

test('CS1: the draft keeps the rev the crate answered, and the save PUTs it', async () => {
  const draft = draftOf(opened);
  assert.equal(draft.rev, 41, "the editor's draft carries the crate's rev");
  await updateCrate('cr-1', draft.name, draft.conditions, draft.off ?? [], draft.rev!);
  assert.equal(asked.length, 1);
  assert.equal(asked[0].method, 'PUT');
  assert.match(asked[0].url, /\/api\/crates\/cr-1$/);
  assert.deepEqual(asked[0].body, { name: 'Dub', conditions: [], off: ['cratarr/IN'], rev: 41 });
});

test("CS2: a crate changed since is refused in the crate's words", async () => {
  const words = 'The crate changed meanwhile: look at it again.';
  answer = () => Response.json({ error: words }, { status: 409 });
  await assert.rejects(updateCrate('cr-1', 'Dub', [], [], 41), (e: unknown) => e instanceof ApiError && e.message === words && e.status === 409);
});

test('CS3: a kept draft goes on only with the rev its editor read', () => {
  const kept = { ...draftOf(opened), rev: 41 };
  assert.deepEqual(resumable('cr-1', kept), kept, 'with its rev: resumed');
  const { rev: _, ...without } = kept;
  assert.equal(resumable('cr-1', without), null, "an existing crate's draft with none: the crate opened as it stands");
  assert.deepEqual(resumable(null, { name: 'New', conditions: [] }), { name: 'New', conditions: [] }, "a new crate's needs none");
  assert.equal(resumable('cr-1', null), null);
});

test('CS4: a new crate posts no rev', async () => {
  await createCrate('New', [], []);
  assert.equal(asked[0].method, 'POST');
  assert.deepEqual(asked[0].body, { name: 'New', conditions: [], off: [] });
});
