// A record's track list grouped by disc (0.19.1, the owner, 2026-12-08, from 0.19.0's staging: Die Walküre's 45 tracks in one
// run). On a record of more than one disc, a "Disc 1", "Disc 2" heading over each disc's tracks, their numbers from 1 again; one
// disc, no heading (as Apple Music, Spotify, Plexamp and Roon). The discs are the record's places (`rows[].disc`, as the
// album's `discs` count them since 0.19), a row with none on the first.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { discHeads } = await import('../src/lib/discHeads.ts');

const rows = (...discs: (number | null | undefined)[]) => discs.map((disc) => ({ disc }));

test('one disc: no headings, the list as it was', () => {
  assert.equal(discHeads(rows(1, 1, 1)), null);
  assert.equal(discHeads(rows(null, undefined, null)), null);
});

test('three discs: a heading where each starts, the numbers from 1 on each', () => {
  const d = discHeads(rows(1, 1, 2, 2, 2, 3));
  assert.ok(d);
  assert.deepEqual([...d.heads], [
    [0, 1],
    [2, 2],
    [5, 3],
  ]);
  assert.deepEqual(d.numbers, [1, 2, 1, 2, 3, 1]);
});

test('a row with no disc is on the first', () => {
  const d = discHeads(rows(null, 1, 2));
  assert.ok(d);
  assert.deepEqual([...d.heads], [
    [0, 1],
    [2, 2],
  ]);
  assert.deepEqual(d.numbers, [1, 2, 1]);
});

test('a disc with a gap before it (disc 3 missing its own files): named as its place says', () => {
  const d = discHeads(rows(1, 1, 3));
  assert.ok(d);
  assert.deepEqual([...d.heads], [
    [0, 1],
    [2, 3],
  ]);
});
