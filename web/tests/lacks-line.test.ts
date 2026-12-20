// An Incoming record's card says what it lacks of what the library requires (the owner, 2026-10-24), its words the server's
// (`Lacks::words`). A source it says only when it has none at all, as "No source" (issue #3; the owner, 0.19.8: "No source, only
// when none at all"): never "Missing source", which is what the card said in 0.19.8 beside every other word's "Missing".
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { lacksLine } = await import('../src/lib/lacksLine.ts');

test('a card lacking only a source says "No source"', () => {
  assert.equal(lacksLine(['source']), 'No source');
});

test('the other words keep their "Missing", the source its "No source" after them', () => {
  assert.equal(lacksLine(['cover', 'year']), 'Missing cover, year');
  assert.equal(lacksLine(['year', 'source']), 'Missing year · No source');
});

test('nothing lacked, nothing said', () => {
  assert.equal(lacksLine([]), '');
});
