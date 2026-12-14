// An artist's records not had and Discover's missing list (lib/missingRows): rows as the server sends them since 3a-5 (the
// record list's shape: its record as `id`, its credit as `credit`, its kind as `type`; no `id` for a list row no record holds).
// 0.18.0-0.18.2 read the old names, so every tile opened `album:cratarr/undefined` ("The server could not read this album").
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { missingKey, missingOpenable, missingLine, versionsLine } = await import('../src/lib/missingRows.ts');

// Two rows exactly as GET /api/artists/missing answers (discover::Missing's serde): one a record holds, one a list row.
const held = JSON.parse('{"id":"al-5","title":"Pachyman In Dub","credit":"Pachyman","year":2021,"type":"Album","cover":"/api/records/al-5/cover","release_group":"g-1"}');
const row = JSON.parse('{"title":"The Return Of…","credit":"Pachyman","year":2023,"type":"EP","cover":"","discogs_master":77,"bandcamp":"https://pachyman.bandcamp.com/album/x"}');

test('a row a record holds opens that record, by the id the server sends', () => {
  assert.equal(missingKey(held), 'al-5');
  assert.deepEqual(missingOpenable(held), { record: 'al-5', release_group: 'g-1', discogs_master: null, discogs_release: null, title: 'Pachyman In Dub', artist: 'Pachyman', year: 2021, bandcamp: null });
});

test('a list row no record holds opens by its references, never by an undefined id', () => {
  const o = missingOpenable(row);
  assert.equal(o.record, null);
  assert.equal(o.discogs_master, 77);
  assert.equal(o.artist, 'Pachyman', 'its credit, not undefined');
  assert.equal(o.bandcamp, 'https://pachyman.bandcamp.com/album/x');
  assert.equal(missingKey(row), 'd77');
});

test("each row's key is its own: no two undefined keys in a keyed list", () => {
  const rows = [held, row, { title: 'A', credit: 'P', year: 2020, type: null, cover: '', release_group: 'g-9' }, { title: 'B', credit: 'P', year: null, type: null, cover: '', bandcamp: 'https://p.bandcamp.com/album/b' }];
  const keys = rows.map(missingKey);
  assert.ok(keys.every((k) => typeof k === 'string' && k.length > 0 && !k.includes('undefined')), keys.join(', '));
  assert.equal(new Set(keys).size, rows.length, keys.join(', '));
});

test("a row's line: its credit, year and a kind other than Album", () => {
  assert.equal(missingLine(held), 'Pachyman · 2021');
  assert.equal(missingLine(row), 'Pachyman · 2023 · EP');
});

// The discography fold (the owner, 2026-12-08): the server sends one card for the release groups of one title, kind and date,
// holding them in `versions`, with no references of its own; the card says how many, and opens them side by side.
const v1 = { title: 'Dusty Rainbow From the Dark', credit: 'Wax Tailor', year: 2012, type: 'Album', cover: '/c/g-1', release_group: 'g-1', released: '2012-09-10' };
const v2 = { ...v1, cover: '/c/g-2', release_group: 'g-2' };
const card = JSON.parse(JSON.stringify({ title: v1.title, credit: v1.credit, year: 2012, type: 'Album', cover: '/c/g-1', released: '2012-09-10', versions: [v1, v2] }));

test('a card of versions says how many; a single record says nothing of versions', () => {
  assert.equal(versionsLine(card), '2 versions');
  assert.equal(versionsLine({ ...card, versions: [v1, v2, { ...v1, release_group: 'g-3' }] }), '3 versions');
  assert.equal(versionsLine(held), null);
  assert.equal(versionsLine({ ...held, versions: [] }), null);
});

test("a card of versions is keyed by its versions, never by the first one's key nor by its names", () => {
  const keys = [card, v1, v2, { ...v1, release_group: undefined }].map(missingKey);
  assert.equal(new Set(keys).size, keys.length, keys.join(', '));
  assert.equal(missingKey(card), 'v:g-1+g-2');
});
