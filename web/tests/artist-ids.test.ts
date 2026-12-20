// One artist page by id (W10, lib/artistIds): Cratarr's own artist asked for by their id for life, opened by name where only a
// name is known and moved to the id the server answers; Bandcamp's and Discover's artists go to Cratarr's page, a server's and
// the device's stay by name; a number only where a list shows two of one name; a related or Beyond artist opened by id, else by
// their MusicBrainz id, else by name.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { albumChips, artistAsk, artistLabel, artistOpen, artistSource, artistTitle, cardArtists, isArtistId, movedTo } = await import('../src/lib/artistIds.ts');

test('an id is asked by id, a name by name, and an artist called like an id is no id', () => {
  assert.deepEqual(artistAsk('ar-12'), { id: 'ar-12' });
  assert.deepEqual(artistAsk('Rone'), { name: 'Rone' });
  assert.deepEqual(artistAsk('ar-'), { name: 'ar-' });
  assert.deepEqual(artistAsk('ar-12 Remixed'), { name: 'ar-12 Remixed' });
  assert.ok(isArtistId('ar-1') && !isArtistId('al-1') && !isArtistId('AR-1'));
});

test('opened by name, the page moves to the id the server answers; opened by id, or of a name nobody has, it stays', () => {
  assert.equal(movedTo('cratarr', 'Rone', { id: 'ar-31' }), 'ar-31');
  assert.equal(movedTo('cratarr', 'ar-31', { id: 'ar-31' }), null);
  assert.equal(movedTo('cratarr', 'Nobody', { id: null }), null);
  assert.equal(movedTo('cratarr', 'Nobody', {}), null);
});

test("Bandcamp's and Discover's artists go to Cratarr's page; a server's and the device's stay by name", () => {
  assert.equal(artistSource('bandcamp'), 'cratarr');
  assert.equal(artistSource('discover'), 'cratarr');
  assert.equal(artistSource('cratarr'), 'cratarr');
  assert.equal(artistSource('device'), 'device');
  assert.equal(artistSource('jellyfin-home'), 'jellyfin-home');
  assert.equal(movedTo('device', 'Rone', { id: 'ar-31' }), null);
  assert.equal(movedTo('jellyfin-home', 'Rone', { id: 'ar-31' }), null);
});

test("the page's title is the name the server says, plain with namesakes; an id says nothing until then", () => {
  assert.equal(artistTitle('ar-31', 'Rone'), 'Rone');
  assert.equal(artistTitle('ar-31', undefined), '');
  assert.equal(artistTitle('Rone', null), 'Rone');
  assert.equal(artistTitle('ar-31', 'ar-31'), '');
});

test('a number only where a list shows two of one name, and the server gave it', () => {
  const shown = ['Rone', 'rone ', 'Air'];
  assert.equal(artistLabel('Rone', 2, shown), 'Rone (2)');
  assert.equal(artistLabel('Air', 1, shown), 'Air');
  assert.equal(artistLabel('Rone', undefined, shown), 'Rone');
  assert.equal(artistLabel('Rone', 1, ['Rone']), 'Rone');
});

test('a related or Beyond artist opens by their id, else by their MusicBrainz id, else by name', () => {
  assert.deepEqual(artistOpen({ id: 'ar-4', mbid: 'm1', name: 'Rone' }), { id: 'ar-4' });
  assert.deepEqual(artistOpen({ id: null, mbid: 'm1', name: 'Rone' }), { mbid: 'm1', name: 'Rone' });
  assert.deepEqual(artistOpen({ name: 'Rone' }), { name: 'Rone' });
  assert.deepEqual(artistOpen({ id: 'Rone', name: 'Rone' }), { name: 'Rone' }, 'a name is no id');
});

test("a record's chips: one per artist of its own credit, with ids, before the library list has it (M8); each asks by id (M9)", () => {
  const two = [
    { name: 'Glass Harbour', id: 'ar-4' },
    { name: 'Kite Theory', id: 'ar-9' },
  ];
  // A record not had has no row in the library list: its view's credit alone gives the chips.
  assert.deepEqual(albumChips('Glass Harbour & Kite Theory', 'Glass Harbour & Kite Theory', two, null), [
    { ask: 'ar-4', label: 'Glass Harbour' },
    { ask: 'ar-9', label: 'Kite Theory' },
  ]);
  // A record had, opened before the list loads, and after: two chips both times, never one then two.
  assert.deepEqual(albumChips('Glass Harbour & Kite Theory', 'Glass Harbour & Kite Theory', two, two), albumChips('Glass Harbour & Kite Theory', 'Glass Harbour & Kite Theory', two, null));
  // The second of two of one name: their photo, their heart and their page, by their id, never the first's by the name.
  assert.deepEqual(albumChips('Coma', 'Coma', [{ name: 'Coma', id: 'ar-77' }], [{ name: 'Coma', id: 'ar-77' }]), [{ ask: 'ar-77', label: 'Coma' }]);
  // One credited: their name on the chip, never the credit's line (the owner, 2026-12-20, by question: "Always the artist's name").
  assert.deepEqual(albumChips('Glass Harbour feat. Ana', 'Glass Harbour', [{ name: 'Glass Harbour', id: 'ar-4' }], null), [{ ask: 'ar-4', label: 'Glass Harbour' }]);
});

test("one credited artist's chip names that artist, never the files' album artist: a sort form is no name", () => {
  // The files' album artist in its sort form, the artist it opens by their name (0.19.8: the chip read "hawk and a hacksaw, a").
  const hawk = [{ name: 'A Hawk and a Hacksaw', id: 'ar-21' }];
  assert.deepEqual(albumChips('hawk and a hacksaw, a', 'hawk and a hacksaw, a', hawk, null, true), [{ ask: 'ar-21', label: 'A Hawk and a Hacksaw' }]);
  assert.deepEqual(albumChips('hawk and a hacksaw, a', 'hawk and a hacksaw, a', undefined, hawk, true), [{ ask: 'ar-21', label: 'A Hawk and a Hacksaw' }], 'by the list too');
});

test("without the view's credit (another server, the device, an answer before it): the list's artists, else the main artist", () => {
  // The library list's row names each artist with its id (3a-3, every row): the chips ask by it before the record's view answers.
  assert.deepEqual(albumChips('A & B', 'A & B', undefined, [{ id: 'ar-1', name: 'A' }, { id: 'ar-2', name: 'B' }]), [
    { ask: 'ar-1', label: 'A' },
    { ask: 'ar-2', label: 'B' },
  ]);
  // Another server's ids, or none (the device): by name.
  assert.deepEqual(albumChips('A & B', 'A & B', undefined, [{ id: '9f1c', name: 'A' }, { id: null, name: 'B' }]), [
    { ask: 'A', label: 'A' },
    { ask: 'B', label: 'B' },
  ]);
  assert.deepEqual(albumChips('A feat. B', 'A', undefined, null), [{ ask: 'A', label: 'A' }], 'the main artist it opens, by name');
  assert.deepEqual(albumChips('A feat. B', 'A', [], []), [{ ask: 'A', label: 'A' }]);
  // A credit with no id is asked by its name; an id of another kind is no artist's.
  assert.deepEqual(albumChips('A & B', 'A & B', [{ name: 'A', id: null }, { name: 'B', id: 'al-3' }], null), [
    { ask: 'A', label: 'A' },
    { ask: 'B', label: 'B' },
  ]);
  assert.deepEqual(albumChips(null, null, undefined, null), []);
  assert.deepEqual(albumChips('feat. X', null, undefined, null), [{ ask: null, label: 'feat. X' }], 'no one to open: the chip shown, unable');
});

test("the record page's chips are these, over its view's credit; each asks for its photo and heart, and opens, by its own ask", () => {
  const src = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  assert.match(src, /album && albumHead \? albumChips\(albumHead\.artist, mainArtist\(albumHead\.artist\), albumHead\.artists, listedHere\?\.a\.artists, artistSource\(album\.source\) === 'cratarr'\) : \[\]/);
  assert.match(src, /labels: r\.labels, artists: r\.artists, bandcamp/, "the view's credit kept with its head");
  // Its photo by its own ask: by an id, that artist's one entry's (SCENARIOS-DC3 LVA.2); by a name, the artist store's.
  assert.match(src, /artistFavorite\(from, ask\)[\s\S]{0,600}isArtistId\(ask\)\) stops\.push\(untrack\(\(\) => artists\.watch\(ask, [\s\S]{0,300}getArtistAbout\(ask\)/);
  assert.match(src, /onclick=\{\(\) => chip\.ask && goToArtist\(album\.source, chip\.ask\)\}/);
});

test("a Cratarr record's chips ask by id alone (SCENARIOS-CI CI.2, CI.3): one known only by a name is shown, unable", () => {
  const line = 'Tara Clerkin & Memotone';
  assert.deepEqual(albumChips(line, line, undefined, null, true), [{ ask: null, label: line }], 'never the line by name');
  assert.deepEqual(albumChips(line, line, [], [], true), [{ ask: null, label: line }]);
  assert.deepEqual(albumChips('A & B', 'A & B', [{ name: 'A', id: null }, { name: 'B', id: 'ar-3' }], null, true), [
    { ask: null, label: 'A' },
    { ask: 'ar-3', label: 'B' },
  ]);
  // Its read credited it: one button per credited artist, each by their id.
  assert.deepEqual(albumChips(line, line, [{ name: 'Tara Clerkin', id: 'ar-9001' }, { name: 'Memotone', id: 'ar-2286' }], null, true), [
    { ask: 'ar-9001', label: 'Tara Clerkin' },
    { ask: 'ar-2286', label: 'Memotone' },
  ]);
});

test("a Discover card's Go to (CI.2, CI.3): each credited artist here by id; one credited alone by their MusicBrainz id; never a name", () => {
  const [tara, memotone] = ['4a1b0000-0000-4000-8000-000000000001', '4a1b0000-0000-4000-8000-000000000002'];
  const line = 'Tara Clerkin & Memotone';
  assert.deepEqual(cardArtists({ artist: line, credited: [{ mbid: tara }, { mbid: memotone, id: 'ar-2286', name: 'Memotone' }] }), [{ label: 'Memotone', open: { id: 'ar-2286' } }]);
  assert.deepEqual(cardArtists({ artist: 'Tara Clerkin', credited: [{ mbid: tara }] }), [{ label: 'Tara Clerkin', open: { mbid: tara, name: 'Tara Clerkin' } }]);
  assert.deepEqual(cardArtists({ artist: line, credited: [{ mbid: tara }, { mbid: memotone }] }), [], 'a shared credit nobody here holds: through the record');
  assert.deepEqual(cardArtists({ artist: 'Air', artist_mbid: '5ec7' }), [{ label: 'Air', open: { mbid: '5ec7', name: 'Air' } }], 'a discography card (G7)');
  assert.deepEqual(cardArtists({ artist: 'Air' }), [], 'a name alone opens nothing');
  const discover = readFileSync(new URL('../src/Discover.svelte', import.meta.url), 'utf8');
  assert.match(discover, /\{#each cardArtists\(a\) as x/);
  assert.doesNotMatch(discover, /goToArtist\('cratarr', a\.artist\)/);
});
