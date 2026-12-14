// A vinyl record's side headings (0.19.1, SCENARIOS-SD; the owner, 2026-12-08): "Disc 1 · Side A" where a side starts, from Discogs'
// list of the record, only where that list holds every row at its place.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { sideHeads } = (await import('../src/lib/discHeads.ts')) as typeof import('../src/lib/discHeads.ts');

const rows = (...places: [number, number][]) => places.map(([disc, track]) => ({ disc, track }));
const list = (...places: [number, number, string?][]) => places.map(([disc, position, side]) => ({ disc, position, side }));
const heads = (m: Map<number, string> | null) => (m ? Object.fromEntries(m) : null);

test('a single LP: Side A, Side B', () => {
  const l = list([1, 1, 'A'], [1, 2, 'A'], [1, 3, 'B'], [1, 4, 'B']);
  assert.deepEqual(heads(sideHeads(rows([1, 1], [1, 2], [1, 3], [1, 4]), l)), { 0: 'Side A', 2: 'Side B' });
});

test('a double LP: each side with its disc', () => {
  const l = list([1, 1, 'A'], [1, 2, 'A'], [1, 3, 'B'], [2, 1, 'C'], [2, 2, 'D']);
  assert.deepEqual(heads(sideHeads(rows([1, 1], [1, 2], [1, 3], [2, 1], [2, 2]), l)), {
    0: 'Disc 1 · Side A',
    2: 'Disc 1 · Side B',
    3: 'Disc 2 · Side C',
    4: 'Disc 2 · Side D',
  });
});

test('a part a search left: a heading where its first row is', () => {
  const l = list([1, 1, 'A'], [1, 2, 'A'], [1, 3, 'B'], [1, 4, 'B']);
  assert.deepEqual(heads(sideHeads(rows([1, 2], [1, 4]), l)), { 0: 'Side A', 1: 'Side B' });
});

test('none: a CD, a row the list does not hold, no list', () => {
  assert.equal(sideHeads(rows([1, 1], [1, 2]), list([1, 1], [1, 2])), null, 'a CD names no side');
  assert.equal(sideHeads(rows([1, 1], [1, 5]), list([1, 1, 'A'], [1, 2, 'B'])), null, 'placed by another list');
  assert.equal(sideHeads(rows([1, 1]), []), null);
});
