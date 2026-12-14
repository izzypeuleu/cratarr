// A track's "Exclude this track everywhere" switch (the owner, 2026-10-31; lib/excludedIds): it shows only what its
// source's list says, and each change keeps the list true both ways.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { excludedIn, withExcluded } = await import('../src/lib/excludedIds.ts');

test('a track reads as excluded only from its own source, and unknown while that list is not read', () => {
  const lists = { cratarr: ['a', 'b'] };
  assert.equal(excludedIn(lists, 'cratarr', 'a'), true);
  assert.equal(excludedIn(lists, 'cratarr', 'c'), false);
  assert.equal(excludedIn(lists, 'other', 'a'), null);
});

test('excluding and taking back change the list once, each way', () => {
  const lists = { cratarr: ['a'] };
  const out = withExcluded(lists, 'cratarr', ['b'], true);
  assert.deepEqual(out.cratarr, ['a', 'b']);
  assert.deepEqual(withExcluded(out, 'cratarr', ['b'], true).cratarr, ['a', 'b']);
  assert.deepEqual(withExcluded(out, 'cratarr', ['a', 'b'], false).cratarr, []);
  assert.deepEqual(lists.cratarr, ['a']);
});

test('an unread list stays unread: no switch is shown on a guess', () => {
  const lists = { cratarr: ['a'] };
  assert.equal(withExcluded(lists, 'other', ['x'], true), lists);
  assert.equal(excludedIn(withExcluded(lists, 'other', ['x'], true), 'other', 'x'), null);
});

// UPG.4's Out rows (SCENARIOS-DC3.md UPG.2, UPG.4; UPG-REPORT: "the server's key is the artist's id now: take the answer's"): an
// artist's row of an Out list (everywhere's, a crate's) is found by the artist's id where the page knows it, so a namesake shown
// "Salamanda (1)" is the row of the artist opened; a row this device made by a name before the answer, by that name. Red first:
// rows were found by name alone.
test("UPG.4: an artist's Out row by its id where known, a row made by a name by that name", async () => {
  const { rowOf } = (await import('../src/lib/excludedRows.ts').catch(() => ({}))) as {
    rowOf?: (rows: { key: string; name: string }[] | null, name: string, id?: string | null) => { key: string } | undefined;
  };
  assert.equal(typeof rowOf, 'function', 'excludedRows.rowOf');
  const rows = [
    { key: 'ar-221', name: 'Salamanda (1)' },
    { key: 'ar-222', name: 'Salamanda (2)' },
    { key: 'kettel', name: 'Kettel' },
  ];
  assert.equal(rowOf!(rows, 'Salamanda', 'ar-222')?.key, 'ar-222', 'the namesake opened');
  assert.equal(rowOf!(rows, 'Salamanda', 'ar-223'), undefined, 'another Salamanda: not out');
  assert.equal(rowOf!(rows, 'Kettel', 'ar-283')?.key, 'kettel', "a row made by a name, by that name");
  assert.equal(rowOf!(rows, 'Salamanda (1)')?.key, 'ar-221', 'a row taken back by its own shown name');
  assert.equal(rowOf!(null, 'Kettel', 'ar-283'), undefined);
  const menu = (await import('node:fs')).readFileSync(new URL('../src/lib/ArtistMenu.svelte', import.meta.url), 'utf8');
  assert.ok(menu.includes('excludedEverywhere(name, id)') && menu.includes('notInThisCrate(crate, name, id)'), "the artist's menu asks by id");
});
