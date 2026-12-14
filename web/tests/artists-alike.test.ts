// Class 1 of the 0.19.1 artist audit (the owner, 2026-12-08: "maybe one artist"): Health's Artists perhaps one lists artists whose
// names fold alike; each item offers Keep for each of its artists, an administrator's word, which joins the others into it
// (POST /api/artists/{id}/join, MATCH.8, its Undo in the toast). Which items offer it is the when-table's (lib/healthTools), the
// joins its pure plan; the tools' page is read. Red first: no item offered Keep.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { itemTools, joinsFor } from '../src/lib/healthTools.ts';

const src = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const item = (o: object) => ({ title: "Fat Freddy's Drop", line: 'Also spelled Fat Freddys Drop', ...o }) as never;
const three = item({ artists: [['ar-2', "Fat Freddy's Drop"], ['ar-1', 'Fat Freddys Drop'], ['ar-7', 'Fat Freddy’s Drop']] });

test('an Artists perhaps one item offers Keep to an administrator, only there, only with two artists or more', () => {
  assert.ok(itemTools('library:artists-alike', three, { admin: true }).includes('keepArtist'));
  assert.ok(!itemTools('library:artists-alike', three, { admin: false }).includes('keepArtist'), "an administrator's word");
  assert.ok(!itemTools('library:artists-alike', item({ artists: [['ar-2', "Fat Freddy's Drop"]] }), { admin: true }).includes('keepArtist'), 'one alone');
  assert.ok(!itemTools('library:cover', three, { admin: true }).includes('keepArtist'), 'only this finding');
});

test('Keep joins every other artist of the item into the one kept, in the item order', () => {
  assert.deepEqual(joinsFor(three, 'ar-2'), [['ar-1', 'ar-2'], ['ar-7', 'ar-2']]);
  assert.deepEqual(joinsFor(three, 'ar-1'), [['ar-2', 'ar-1'], ['ar-7', 'ar-1']], 'any of them kept');
  assert.deepEqual(joinsFor(three, 'ar-9'), [], 'one not among them: nothing');
});

test('the item tools offer Keep for each artist, join through the one join call, and say it with Undo', () => {
  const tools = src('HealthItemTools.svelte');
  assert.match(tools, /has\('keepArtist'\)/);
  assert.match(tools, /joinsFor\(x, /);
  assert.match(tools, /joinArtist\(/);
  assert.match(tools, /withUndo\(/);
  assert.match(src('api.ts'), /export const joinArtist = \(id: string, into: string\) => post<Answer<[A-Za-z]+>>\(`\/api\/artists\/\$\{encodeURIComponent\(id\)\}\/join`, \{ into \}\)/);
});

// Keep apart (the owner, 2026-12-08): artists who only share a name, said so by hand, are listed no more
// (POST /api/artists/apart, its Undo in the toast). Red first: no item offered it.
test('an Artists perhaps one item offers Keep apart to an administrator, after its Keeps', () => {
  assert.deepEqual(itemTools('library:artists-alike', three, { admin: true }).filter((k) => k.startsWith('keep')), ['keepArtist', 'keepApart']);
  assert.ok(!itemTools('library:artists-alike', three, { admin: false }).includes('keepApart'), "an administrator's word");
  assert.ok(!itemTools('library:artists-alike', item({ artists: [['ar-2', "Fat Freddy's Drop"]] }), { admin: true }).includes('keepApart'), 'one alone');
  const tools = src('HealthItemTools.svelte');
  assert.match(tools, /has\('keepApart'\)/);
  assert.match(tools, /keepApart\(x\.artists/);
  assert.match(src('api.ts'), /export const keepApart = \(artists: string\[\]\) => post<Answer<[A-Za-z]+>>\('\/api\/artists\/apart', \{ artists \}\)/);
});
