// Sounds like's curve as asked (lib/likeCurveAsk, 0.11): within a crate's other conditions by POST, its Sounds like and
// those switched off passed over; without any, the GET as before; asked again only when what it counts changes.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { withinOf, curveQuery, curveBody, asksWithin, curveKey } = await import('../src/lib/likeCurveAsk.ts');

const genre = { axis: 'genre', not: false, value: { kind: 'any_of', values: ['Jazz'] } };
const years = { axis: 'year', not: false, value: { kind: 'range', min: 1970, max: 1979 } };
const like = (min?: number) => ({ axis: 'like', not: false, value: { kind: 'like', of: ['ar-1'], count: 1000, ...(min !== undefined ? { min } : {}) } });
const off = { ...years, enabled: false };

test('within: a Sounds like and a condition switched off are passed over', () => {
  assert.deepEqual(withinOf([genre, like(60), off, years]), [genre, years]);
  assert.deepEqual(withinOf([]), []);
});

test('the POST only with conditions to count within', () => {
  assert.equal(asksWithin({ of: ['ar-1'] }), false);
  assert.equal(asksWithin({ of: ['ar-1'], within: [like(60)] }), false);
  assert.equal(asksWithin({ of: ['ar-1'], within: [off] }), false);
  assert.equal(asksWithin({ of: ['ar-1'], within: [genre, like(60)] }), true);
});

test('the GET query as before 0.11', () => {
  const q = curveQuery({ of: ['ar-1', 'al-2'], without: ['cratarr/incoming'], fresh: true, own: true, weights: [1, 0.33333] }, 'cratarr');
  assert.equal(q.get('of'), 'ar-1,al-2');
  assert.equal(q.get('source'), 'cratarr');
  assert.equal(q.get('without'), 'cratarr/incoming');
  assert.equal(q.get('fresh'), 'true');
  assert.equal(q.get('own'), 'true');
  assert.equal(q.get('weights'), '1,0.333');
  assert.equal(curveQuery({ of: ['ar-1'] }).toString(), 'of=ar-1');
});

test("the POST body: seeds as a list, the conditions within, only what's set", () => {
  assert.deepEqual(curveBody({ of: ['ar-1'], within: [genre, like(60)], own: false, fresh: false }), { of: ['ar-1'], conditions: [genre] });
  assert.deepEqual(curveBody({ of: ['ar-1'], within: [genre], without: ['cratarr/incoming'], own: true, weights: [0.5] }), {
    of: ['ar-1'],
    conditions: [genre],
    without: ['cratarr/incoming'],
    own: true,
    weights: [0.5],
  });
});

test("the key: the cut moving or a condition switched off doesn't ask again; a chip does", () => {
  const at = (within: unknown[], own = false) => curveKey({ of: ['ar-1'], within: within as never, own });
  assert.equal(at([genre, like(60)]), at([genre, like(45)]));
  assert.equal(at([genre]), at([genre, off]));
  assert.notEqual(at([genre]), at([genre, years]));
  assert.notEqual(at([genre]), at([genre], true));
  assert.notEqual(curveKey({ of: ['ar-1'] }, 'cratarr'), curveKey({ of: ['ar-1'] }));
});

// SL1 (b), "The curve agrees" (SCENARIOS-SIM.md SL1 (b)): the "how alike" curve for a Sounds like leaves out the seed's own record as
// the crate does, so its counts at each threshold equal the crate's rows. The server takes `records` from the crate's own Like
// (`GET /api/like-curve?records=true`, the POST's `records: true`, LANEB-SMALLS-REPORT); the page copies it from the crate's Like as
// it copies `fresh` and `own`. Red first: the page never sent it, so the curve counted the seed's own record.
const { readFileSync } = await import('node:fs');
const source = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("SL1 (b): a Sounds like that leaves out its seeds' records asks the curve so, by the GET and by the POST", () => {
  assert.equal(curveQuery({ of: ['al-1'], records: true } as never).get('records'), 'true');
  assert.equal(curveQuery({ of: ['al-1'] }).get('records'), null, 'kept by default, as the server reads it');
  assert.equal((curveBody({ of: ['al-1'], within: [genre], records: true } as never) as { records?: boolean }).records, true);
  assert.equal('records' in curveBody({ of: ['al-1'], within: [genre] }), false);
  assert.notEqual(curveKey({ of: ['al-1'], records: true } as never), curveKey({ of: ['al-1'] }), 'a change of it asks again');
});

test("SL1 (b): every curve asked for a crate's Sounds like copies its records, as its fresh and own", () => {
  assert.ok(source('lib/ConditionCard.svelte').includes('fresh: !!v.fresh, weights: v.weights, own: !!v.own, records: !!v.records, mode: v.mode'));
  assert.ok(source('lib/PlaylistView.svelte').includes('fresh: v.fresh, weights: v.weights, own: v.own ?? undefined, records: v.records }'));
  assert.ok(source('lib/CrateSentence.svelte').includes('without: hiddenLibraries(), own, records,'), "the head's curve, from its chips");
});
