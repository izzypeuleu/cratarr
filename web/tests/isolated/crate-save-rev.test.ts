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

// 0.19.9 fix (13), the owner's ruling: a crate saved twice at once (production, 2026-12-20: two saves of one crate together, one
// passed, the other refused) left its editor on the refused draft's rev, and that draft, kept and resumed (CS3), was refused at
// every save after. Now one save of a crate at a time; after a refusal the crate is read again: where it already is what the
// draft says (the double save), it is saved; else the editor takes the crate as it now is, its own changes said unsaved.
const { saveOwnCrate, sameDefinition, afterRefused, staleKept } = await import('../../src/lib/crates.svelte.ts');

test('CS5: one save of a crate at a time: saved twice at once, it is asked once', async () => {
  let release!: () => void;
  const held = new Promise<void>((r) => (release = r));
  const was = globalThis.fetch;
  globalThis.fetch = (async (url: string, init?: RequestInit) => {
    asked.push({ url: String(url), method: init?.method ?? 'GET', body: JSON.parse(String(init?.body ?? '{}')) });
    if (init?.method === 'PUT') await held;
    return init?.method === 'PUT' ? Response.json({ id: 'cr-1', undo: 'u1', rev: 42 }) : Response.json([]);
  }) as typeof fetch;
  const [a, b] = [saveOwnCrate('cr-1', 'Dub', [], [], 41), saveOwnCrate('cr-1', 'Dub', [], [], 41)];
  release();
  const [x, y] = await Promise.all([a, b]);
  assert.equal(asked.filter((q) => q.method === 'PUT').length, 1, 'one PUT');
  assert.deepEqual(x, y);
  await saveOwnCrate('cr-1', 'Dub', [], [], 42);
  assert.equal(asked.filter((q) => q.method === 'PUT').length, 2, 'once it is done, the next save goes');
  globalThis.fetch = was;
});

test("CS6: the same definition: its name, its conditions, its rows left out in any order; never its rev", () => {
  const a = { name: 'Dub', conditions: [{ field: 'genre', op: 'is', value: 'Dub' }] as never[], off: ['x', 'y'], rev: 41 };
  assert.equal(sameDefinition(a, { ...a, off: ['y', 'x'], rev: 99 }), true);
  assert.equal(sameDefinition(a, { ...a, name: 'Dubs' }), false);
  assert.equal(sameDefinition(a, { ...a, conditions: [] }), false);
  assert.equal(sameDefinition(a, { ...a, off: ['x'] }), false);
  assert.equal(sameDefinition({ name: 'Dub', conditions: [] }, { name: 'Dub', conditions: [], off: [] }), true, 'none left out: the same');
});

test('CS7: refused, the crate is read again: already as the draft says, saved; else the crate as it is now', async () => {
  answer = () => Response.json({ ...opened, rev: 43 });
  const twice = await afterRefused('cr-1', draftOf(opened));
  assert.equal(twice.saved, true, 'the double save: the other save was this one');
  assert.equal(twice.fresh.rev, 43);
  const other = await afterRefused('cr-1', { ...draftOf(opened), name: 'Dub II' });
  assert.equal(other.saved, false);
  assert.deepEqual(other.fresh, draftOf({ ...opened, rev: 43 }), 'the crate as it now is, at its rev');
});

test('CS8: a kept draft whose rev the crate has passed is stale: never resumed', () => {
  const kept = draftOf(opened);
  assert.equal(staleKept(kept, 41), false);
  assert.equal(staleKept(kept, 43), true);
  assert.equal(staleKept({ name: 'New', conditions: [] }, 7), false, "a new crate's has none to be stale by");
});

test('CS10: a second save with another definition, while the first is on its way, goes after it at the rev the first made', async () => {
  let release!: () => void;
  const held = new Promise<void>((r) => (release = r));
  const was = globalThis.fetch;
  let rev = 41;
  globalThis.fetch = (async (url: string, init?: RequestInit) => {
    asked.push({ url: String(url), method: init?.method ?? 'GET', body: JSON.parse(String(init?.body ?? '{}')) });
    if (init?.method === 'PUT') await held;
    return init?.method === 'PUT' ? Response.json({ id: 'cr-1', undo: `u${rev + 1}`, rev: ++rev }) : Response.json([]);
  }) as typeof fetch;
  const a = saveOwnCrate('cr-1', 'Dub', [], [], 41);
  const b = saveOwnCrate('cr-1', 'Dub II', [], [], 41);
  release();
  const [x, y] = await Promise.all([a, b]);
  const puts = asked.filter((q) => q.method === 'PUT').map((q) => q.body);
  assert.deepEqual(puts, [{ name: 'Dub', conditions: [], off: [], rev: 41 }, { name: 'Dub II', conditions: [], off: [], rev: 42 }], 'the edit is never dropped');
  assert.notDeepEqual(x, y, "each save its own answer: the second never the first's");
  globalThis.fetch = was;
});

test('CS11: refused, a draft named with spaces around is the crate saved under its trimmed name: saved, never "not saved"', async () => {
  answer = () => Response.json({ ...opened, rev: 43 });
  const again = await afterRefused('cr-1', { ...draftOf(opened), name: 'Dub ' });
  assert.equal(again.saved, true, '"Dub " was saved as "Dub"');
  assert.equal(sameDefinition({ name: ' Dub', conditions: [] }, { name: 'Dub', conditions: [] }), true);
  assert.equal(sameDefinition({ name: 'Dub', conditions: [] }, { name: 'Dubs', conditions: [] }), false);
});
