// MORE (the owner, on production 0.17.0): a record of several artist chips showed "More from" for its first artist alone. Now a row
// per chip, in the chips' order, each only where that artist has other records here, and a record shown under an earlier chip not
// shown again. 3a-3: the library list names each record's artists with their ids, on every row, so a row is that artist's records
// by id, and a namesake's never; an artist the row names without an id (the device, another server) by name. The rule runs
// (lib/albumMore); the record's foot, which takes a whole app, is read.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { moreArtists, moreFrom } from '../src/lib/albumMore.ts';

const src = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
type By = { id: string | null; name: string };
const rec = (id: string, artist: string, year: number, artists: By[]) => ({ id, title: id, artist, year, artists });
const CONTE: By = { id: 'ar-1', name: 'Nicola Conte' };
const PETRELLA: By = { id: 'ar-2', name: 'Gianluca Petrella' };

// The record shown, by both; another by each; one more by both; one by neither; and one by another Nicola Conte.
const SHOWN = rec('al-1', 'Nicola Conte & Gianluca Petrella', 2008, [CONTE, PETRELLA]);
const LIBRARY = [
  SHOWN,
  rec('al-2', 'Nicola Conte', 2004, [CONTE]),
  rec('al-3', 'Gianluca Petrella', 2006, [PETRELLA]),
  rec('al-4', 'Nicola Conte & Gianluca Petrella', 2011, [CONTE, PETRELLA]),
  rec('al-5', 'Bonobo', 2010, [{ id: 'ar-5', name: 'Bonobo' }]),
  rec('al-6', 'Nicola Conte', 2012, [{ id: 'ar-7', name: 'Nicola Conte' }]),
];
const CHIPS = [
  { ask: 'ar-1', label: 'Nicola Conte' },
  { ask: 'ar-2', label: 'Gianluca Petrella' },
];

/** Each row under the record, as the foot draws them: artist and record ids, the empty ones left out. */
const rows = (chips: typeof CHIPS, main: string | null) => {
  const by = moreArtists(chips, main);
  return by.map((artist, i) => ({ artist: artist.label, ids: moreFrom(LIBRARY, SHOWN.id, artist, by.slice(0, i)).map((a) => a.id) })).filter((r) => r.ids.length);
};

test("two chips, each with another record here: both rows show, in the chips' order; the record by both once, under the first", () => {
  assert.deepEqual(rows(CHIPS, 'Nicola Conte'), [
    { artist: 'Nicola Conte', ids: ['al-4', 'al-2'] },
    { artist: 'Gianluca Petrella', ids: ['al-3'] },
  ]);
});

test("two artists of one name: a row is the chip's artist's records by id, never the namesake's", () => {
  assert.ok(!moreFrom(LIBRARY, SHOWN.id, CHIPS[0]).some((a) => a.id === 'al-6'), "the other Nicola Conte's record");
  assert.deepEqual(moreFrom(LIBRARY, SHOWN.id, { ask: 'ar-7', label: 'Nicola Conte' }).map((a) => a.id), ['al-6']);
});

test('an artist a row names without an id (the device, another server) is matched by name; a chip without one, by name', () => {
  const offline = [SHOWN, rec('al-8', 'Nicola Conte', 2001, [{ id: null, name: 'Nicola Conte' }])];
  assert.deepEqual(moreFrom(offline, SHOWN.id, CHIPS[0]).map((a) => a.id), ['al-8']);
  const elsewhere = [rec('x-1', 'A & B', 2000, [{ id: '9f1c', name: 'A' }, { id: '77ab', name: 'B' }]), rec('x-2', 'B', 2003, [{ id: '77ab', name: 'B' }])];
  assert.deepEqual(moreFrom(elsewhere, 'x-1', { ask: 'B', label: 'B' }).map((a) => a.id), ['x-2']);
});

test('an artist with nothing else here shows no row', () => {
  const chips = [...CHIPS, { ask: 'ar-9', label: 'Mario Biondi' }];
  assert.deepEqual(rows(chips, 'Nicola Conte').map((r) => r.artist), ['Nicola Conte', 'Gianluca Petrella']);
  assert.deepEqual(moreFrom(LIBRARY, SHOWN.id, { ask: 'ar-9', label: 'Mario Biondi' }), []);
  // Nor one whose records are all under a row above.
  const [a, b] = [{ id: 'ar-11', name: 'A' }, { id: 'ar-12', name: 'B' }];
  const shared = [rec('al-1', 'A & B', 2000, [a, b]), rec('al-7', 'A & B', 2001, [a, b])];
  assert.deepEqual(moreFrom(shared, 'al-1', { ask: 'ar-12', label: 'B' }, [{ ask: 'ar-11', label: 'A' }]), []);
});

test("a record of one chip keeps its main artist's row, as before; the record itself never shows under it", () => {
  assert.deepEqual(moreArtists([{ ask: 'ar-1', label: 'Nicola Conte feat. Bebo Ferra' }], 'Nicola Conte'), [{ ask: 'ar-1', label: 'Nicola Conte' }]);
  assert.deepEqual(moreArtists([], null), []);
  assert.ok(!moreFrom(LIBRARY, SHOWN.id, CHIPS[0]).some((a) => a.id === SHOWN.id));
  // A chip named twice is one row.
  assert.deepEqual(moreArtists([...CHIPS, { ask: null, label: 'nicola conte' }], null), CHIPS);
});

test("the record's foot draws one AlbumMore per chip, each told the rows above; AlbumMore leaves their records out", () => {
  const view = src('PlaylistView.svelte');
  assert.ok(view.includes('{@const by = moreArtists(albumChipsShown, listedHere?.a.artists?.[0]?.name ?? mainArtist(albumHead.artist))}'));
  assert.ok(view.includes('{#each by as artist, i (artist.ask ?? artist.label)}<AlbumMore source={album.source} album={album.id} {artist} above={by.slice(0, i)} />{/each}'));
  const more = src('AlbumMore.svelte');
  assert.ok(more.includes('const others = $derived(moreFrom(library.view?.sources.find((x) => x.id === source)?.albums ?? [], album, artist, above));'));
  assert.ok(more.includes('{#if others.length}'), 'no row where there is nothing');
});
