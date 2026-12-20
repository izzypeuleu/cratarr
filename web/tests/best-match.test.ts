// Best match (0.19.8; the owner: the Library's records only): while words are typed, the records found in how well their
// name matches them (the rules' matcher's rank), the list's own order between equals; with the words cleared, the order
// chosen again. Each record ranked once.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { bestFirst } = await import('../src/lib/bestMatch.ts');

type Rec = { id: string; title: string };
const RECORDS: Rec[] = ['Train', 'Kind of Blue', 'Blue', 'Blue Train', 'Bluesette'].map((title, i) => ({ id: `al-${i}`, title }));
const RANKS: Record<string, number> = { Blue: 1, 'Blue Train': 0.8, 'Kind of Blue': 0.5, Bluesette: 0.5, Train: -1 };
const aToZ = (a: Rec, b: Rec) => a.title.localeCompare(b.title);
const zToA = (a: Rec, b: Rec) => b.title.localeCompare(a.title);
const titles = (list: readonly Rec[]) => list.map((r) => r.title);

test('no words: the order chosen', () => {
  assert.deepEqual(titles(bestFirst(RECORDS, [], () => assert.fail('ranked with no words'), aToZ)), ['Blue', 'Blue Train', 'Bluesette', 'Kind of Blue', 'Train']);
});

test('words typed: best match first, the order chosen between equals, a bad rank last', () => {
  const rank = (r: Rec) => RANKS[r.title];
  assert.deepEqual(titles(bestFirst(RECORDS, ['blue'], rank, aToZ)), ['Blue', 'Blue Train', 'Bluesette', 'Kind of Blue', 'Train']);
  assert.deepEqual(titles(bestFirst(RECORDS, ['blue'], rank, zToA)), ['Blue', 'Blue Train', 'Kind of Blue', 'Bluesette', 'Train']);
});

test('each record ranked once, the list as given left alone', () => {
  const asked: string[] = [];
  const given = [...RECORDS];
  bestFirst(given, ['blue'], (r) => (asked.push(r.id), RANKS[r.title]), aToZ);
  assert.deepEqual([...asked].sort(), RECORDS.map((r) => r.id).sort());
  assert.deepEqual(given, RECORDS);
});
