// A record not had's rows never say "Missing file" (0.19.9, the owner, by question: "Fix in 0.19.9"). Opened from a label's
// page, every row said it until the record's head entity came: the view's rows carry `missing` (a record not had has no
// files), and the page knew it not had only from the entity. The view says so itself now (`not_had`), with its rows.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { albumRowSub, isNotHad } = await import('../src/lib/recordPage.ts');

test("a record not had by its view's word or its entity's, whichever comes first", () => {
  assert.equal(isNotHad({ not_had: true }, null), true, 'the view before the head');
  assert.equal(isNotHad(null, { state: { is: 'not_had' } }), true, 'the head before the view');
  assert.equal(isNotHad({}, { state: { is: 'had' } }), false);
  assert.equal(isNotHad(null, null), false);
});

test('its rows, come before its head, say no missing file; a copy short of a file still says so', () => {
  const row = { missing: true, artist: 'A' };
  assert.equal(albumRowSub(row, isNotHad({ not_had: true }, null), { artist: 'A' }), undefined);
  assert.equal(albumRowSub(row, isNotHad({}, null), { artist: 'A' }), 'Missing file');
});

test("the record's page reads it from both, and keeps the view's word with its head", () => {
  const view = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  assert.ok(view.includes("const notHad = $derived(!!album && isNotHad(albumHead, headEntity));"));
  assert.match(view, /albumHead = \{[^\n]*\bnot_had: r\.not_had\b/);
});
