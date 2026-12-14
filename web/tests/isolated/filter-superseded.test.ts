// FB4 (0.19's changes; production's memory): an account's filter builds run one at a time, and a newer ask from the same place
// stops the older, which answers "superseded" (409, `superseded: true`). The page drops that answer quietly: nothing said, the
// last answer kept, still waiting for the newer one. Each list asks from a place of its own, so two lists never stop each other.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { effects } from '../harness/pageGlobals.ts';

const { accountLearnt } = await import('../../src/lib/account.ts');
accountLearnt('ann');

const json = { 'content-type': 'application/json' };
const passed = () => new Response(JSON.stringify({ keys: ['al-1'] }), { headers: json });
/** What the filter was asked, and what Cratarr answers. */
let asked: { place?: unknown }[] = [];
let answer: () => Response = passed;
globalThis.fetch = (async (_: string, init?: RequestInit) => {
  asked.push(JSON.parse(String(init?.body ?? '{}')));
  return answer();
}) as typeof fetch;

const { askAtOnce, passing } = await import('../../src/lib/listFilter.svelte.ts');
const { prefs } = await import('../../src/lib/prefs.svelte.ts');
const { toast } = await import('../../src/lib/toast.svelte.ts');

const library = { list: { kind: 'library' as const } };

/** A Library list's filter, run once: what it shows once its answer is in. */
async function shown() {
  const out = passing(() => 'library', () => library as never);
  const before = effects.length;
  askAtOnce('library');
  effects[before - 1]();
  await new Promise((go) => setTimeout(go, 10));
  return out;
}

beforeEach(() => {
  asked = [];
  answer = passed;
  toast.dismiss();
  prefs.filters.library = { conditions: [], on: ['favourites'] };
});

test('a superseded answer is dropped quietly: nothing said, still waiting for the newer one', async () => {
  answer = () => new Response(JSON.stringify({ error: 'A newer filter took its place.', superseded: true }), { status: 409, headers: json });
  const out = await shown();
  assert.equal(toast.current, null, 'nothing said');
  assert.equal(out.keys, null, 'no answer taken from it');
  assert.equal(out.pending, true, 'still waiting: the newer one answers');
});

test('another refusal is still said', async () => {
  answer = () => new Response(JSON.stringify({ error: 'Unknown switch: x.' }), { status: 409, headers: json });
  const out = await shown();
  assert.equal(toast.current?.text, 'Unknown switch: x.');
  assert.equal(out.pending, false);
});

test('each list asks from a place of its own', async () => {
  await shown();
  await shown();
  assert.equal(asked.length, 2);
  assert.equal(typeof asked[0].place, 'string', 'the place rides on the ask');
  assert.notEqual(asked[0].place, asked[1].place, 'two lists never stop each other');
});
