// SCENARIOS-S3.1: a fresh server answers "being prepared" (200 `{ "preparing": true }`) until its crate facts are built. lib/api asks
// again by itself on a record's look-again backoff, so a view keeps its loader and its caller sees only the answer that comes; the
// caller's abort (a view's newer ask, 0181's OneAsk) ends the wait at once, with no further ask.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

const api = (await import('../../src/lib/api.ts')) as Record<string, any>;
const { reach } = (await import('../../src/lib/reach.svelte.ts')) as { reach: { away: boolean } };
const g = globalThis as Record<string, unknown>;
const json = (v: unknown) => new Response(JSON.stringify(v), { status: 200, headers: { 'Content-Type': 'application/json' } });
const page = { source: 'cratarr', total: 1, rows: [{ entry: 'e1', id: 'tr-1', title: 'One' }], genres: [], reasons: [], all_back: 0 };

/** S3.1 (red first): being prepared, then the answer: the caller gets the answer, never the "preparing". */
test('a_preparing_answer_is_asked_again_then_shown', async () => {
  let asked = 0;
  g.fetch = async () => (++asked === 1 ? json({ preparing: true }) : json(page));
  const r = await api.crateRows('like:week', 0, 10);
  assert.equal(asked, 2, 'asked again once it was prepared');
  assert.equal(r.total, 1, 'the answer shown, not the "preparing"');
  assert.equal(reach.away, false, 'being prepared is no sign Cratarr is out of reach');
});

/** S3.1 (red first, Visuals' condition 1): a preparing answer, then the caller aborts during the wait: no second ask. */
test('an_abort_while_preparing_asks_nothing_more', async () => {
  let asked = 0;
  g.fetch = async () => {
    asked++;
    return json({ preparing: true });
  };
  const ask = new AbortController();
  const answer = api.crateRows('like:week', 0, 10, undefined, undefined, undefined, {}, null, ask.signal);
  for (let i = 0; i < 100 && asked < 1; i++) await new Promise((r) => setTimeout(r, 10));
  ask.abort();
  const was = await answer.then(
    (v: unknown) => v,
    (e: unknown) => e,
  );
  assert.equal((was as { name?: string })?.name, 'AbortError', `aborted, not ${JSON.stringify(was)}`);
  await new Promise((r) => setTimeout(r, 4500));
  assert.equal(asked, 1, 'nothing asked after the abort');
  assert.equal(reach.away, false);
});
