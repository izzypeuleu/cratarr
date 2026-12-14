// A record and its copies (lib/copiesRule.ts, docs/explanation/records-and-copies.md): a record shows when any copy is in a library
// switched on; its card has a dot for each library foreign to home, the first kept library; the copy that plays is the
// first on in the server's order, an Incoming one only when the server says so; a record of several copies has a line
// each in its panel.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import type { AlbumCopy, LibraryInfo } from '../src/lib/api.ts';

const { dotsOf, librariesOf, recordOn } = await import('../src/lib/copiesRule.ts');

const library = (id: string, kind: LibraryInfo['kind'], colour: string | null = `#${id}`) => ({ id, name: id.toUpperCase(), kind, colour }) as LibraryInfo;
const INFO = [library('music', 'main'), library('more', 'main'), library('in', 'incoming'), library('own', 'own')];

const copy = (id: string, more: Partial<AlbumCopy> = {}): AlbumCopy => ({
  library: id,
  format: 'FLAC',
  kbps: null,
  bits: 16,
  rate: 44100,
  deletable: false,
  keepable: false,
  keep_to: null,
  lacks: [],
  plays: false,
  added: null,
  size: null,
  tracks: 3,
  job: null,
  ...more,
});
const copies = (...ids: string[]) => ({ copies: ids.map((id) => copy(id)) });

/** Every library on but the named ones. */
const without = (...off: string[]) => (id: string) => !off.includes(id);
const only = (...on: string[]) => (id: string) => on.includes(id);
const named = (dots: { name: string }[]) => dots.map((d) => d.name);

test('a record shows while any of its copies is in a library switched on', () => {
  assert.equal(recordOn(copies('music', 'own'), without('music')), true);
  assert.equal(recordOn(copies('music', 'own'), without('own')), true);
  assert.equal(recordOn(copies('music', 'own'), without('music', 'own')), false);
});

test('an Incoming copy alone on still shows its record: the Library is where it is found', () => {
  assert.equal(recordOn(copies('music', 'in'), only('in')), true);
});

test('a record with no copies is in no library, and a list with no libraries always shows', () => {
  assert.equal(recordOn({ copies: [] }, only('music')), false);
  assert.equal(recordOn({}, only()), true);
});

test('a list that names one library goes by it, and copies win where both are sent', () => {
  assert.equal(recordOn({ library: 'music' }, only('music')), true);
  assert.equal(recordOn({ library: 'music' }, only('own')), false);
  assert.equal(recordOn({ library: 'music', ...copies('music', 'own') }, only('own')), true);
  assert.deepEqual(librariesOf({ library: 'music', ...copies('own', 'music') }), ['own', 'music']);
});

// A card's dots (the owner, 2026-11-06). Home is the first kept library in the libraries' order: in INFO, Music.
test('a record only in home has no dot: home goes without saying', () => {
  assert.deepEqual(dotsOf(copies('music'), INFO, without()), []);
});

test('a record only in a second library has its dot, so it says where it lies', () => {
  assert.deepEqual(dotsOf(copies('more'), INFO, without()), [{ id: 'more', colour: '#more', name: 'MORE' }]);
});

test('a record in home and a second library shows both, in the list\'s order, each in its library\'s colour: a duplicate', () => {
  assert.deepEqual(dotsOf(copies('more', 'music'), INFO, without()), [
    { id: 'more', colour: '#more', name: 'MORE' },
    { id: 'music', colour: '#music', name: 'MUSIC' },
  ]);
});

test('home and Incoming read Incoming\'s dot alone: a copy waiting makes no duplicate', () => {
  assert.deepEqual(named(dotsOf(copies('music', 'in'), INFO, without())), ['IN']);
});

test('a second library and Incoming read both', () => {
  assert.deepEqual(named(dotsOf(copies('more', 'in'), INFO, without())), ['MORE', 'IN']);
});

test('home and own music show both: own music is a kept library like any', () => {
  assert.deepEqual(named(dotsOf(copies('music', 'own'), INFO, without())), ['MUSIC', 'OWN']);
});

test('a record only in own music has its dot', () => {
  assert.deepEqual(named(dotsOf(copies('own'), INFO, without())), ['OWN']);
});

test('every Incoming library holding a record has its dot, one each, with a kept copy or without', () => {
  const two = [...INFO, library('wait', 'incoming')];
  assert.deepEqual(named(dotsOf(copies('music', 'in', 'wait'), two, without())), ['IN', 'WAIT']);
  assert.deepEqual(named(dotsOf(copies('in', 'wait'), two, without())), ['IN', 'WAIT']);
  assert.deepEqual(named(dotsOf(copies('in'), INFO, without())), ['IN']);
});

test('a server of one library has no dots, whichever kind it is', () => {
  assert.deepEqual(dotsOf(copies('music'), [library('music', 'main')], without()), []);
  assert.deepEqual(dotsOf(copies('in'), [library('in', 'incoming')], without()), []);
});

test('no dots where the list has no libraries, or says nothing of them', () => {
  assert.deepEqual(dotsOf({}, INFO, without()), []);
  assert.deepEqual(dotsOf(copies('music'), undefined, without()), []);
  assert.deepEqual(dotsOf(copies('gone'), INFO, without()), []);
});

test('home is the first kept library in the libraries\' order, of either kind, and never an Incoming one listed first', () => {
  const ownFirst = [library('own', 'own'), library('music', 'main')];
  assert.deepEqual(dotsOf(copies('own'), ownFirst, without()), []);
  assert.deepEqual(named(dotsOf(copies('music'), ownFirst, without())), ['MUSIC']);
  const waitingFirst = [library('in', 'incoming'), library('music', 'main'), library('more', 'main')];
  assert.deepEqual(dotsOf(copies('music'), waitingFirst, without()), []);
  assert.deepEqual(named(dotsOf(copies('more'), waitingFirst, without())), ['MORE']);
});

test('a switch does not change what home means: with home off a record in a second library keeps its dot', () => {
  assert.deepEqual(named(dotsOf(copies('more'), INFO, without('music'))), ['MORE']);
  assert.deepEqual(named(dotsOf(copies('music', 'more'), INFO, without('music'))), ['MORE']);
});

test('how many libraries are on says nothing of a dot: one on alone says what it says among others', () => {
  const pair = [library('music', 'main'), library('more', 'main')];
  assert.deepEqual(named(dotsOf(copies('more'), pair, only('more'))), ['MORE']);
  assert.deepEqual(named(dotsOf(copies('in'), INFO, only('in'))), ['IN']);
  assert.deepEqual(dotsOf(copies('music'), INFO, only('music')), []);
});

test('a library with nothing in it changes nothing: home stays calm beside own music before its first use', () => {
  assert.deepEqual(dotsOf(copies('music'), INFO, only('music', 'own')), []);
});

test('a library with no colour has no dot, and the others keep theirs', () => {
  const plain = [library('music', 'main', null), library('in', 'incoming'), library('own', 'own')];
  assert.deepEqual(named(dotsOf(copies('music', 'own'), plain, without())), ['OWN']);
  assert.deepEqual(named(dotsOf(copies('music', 'in'), plain, without())), ['IN']);
  assert.deepEqual(named(dotsOf(copies('music', 'more'), [library('music', 'main'), library('more', 'main', null)], without())), ['MUSIC']);
});

test('a copy in a library switched off has no dot while another copy is on, and makes no duplicate', () => {
  assert.deepEqual(named(dotsOf(copies('more', 'own'), INFO, without('own'))), ['MORE']);
  assert.deepEqual(dotsOf(copies('music', 'own'), INFO, without('own')), []);
  assert.deepEqual(dotsOf(copies('music', 'in'), INFO, without('in')), []);
});

test('with the kept library off, the Incoming copy that shows the record has its dot', () => {
  assert.deepEqual(named(dotsOf(copies('music', 'in'), INFO, without('music'))), ['IN']);
});

test('a card reached with all its libraries off names where it lies, home too', () => {
  assert.deepEqual(named(dotsOf(copies('music', 'in'), INFO, without('music', 'in'))), ['MUSIC', 'IN']);
  assert.deepEqual(named(dotsOf(copies('music'), INFO, without('music'))), ['MUSIC']);
  assert.deepEqual(named(dotsOf({ library: 'in' }, INFO, without('in'))), ['IN']);
});

test('two folders of one library are one dot and one name, and of home no duplicate', () => {
  assert.deepEqual(named(dotsOf(copies('music', 'music', 'own'), INFO, without())), ['MUSIC', 'OWN']);
  assert.deepEqual(named(dotsOf(copies('in', 'in'), INFO, without())), ['IN']);
  assert.deepEqual(dotsOf(copies('music', 'music'), INFO, without()), []);
  assert.deepEqual(librariesOf(copies('music', 'music')), ['music']);
});

test('a list that names one library goes by that library', () => {
  assert.deepEqual(named(dotsOf({ library: 'in' }, INFO, without())), ['IN']);
  assert.deepEqual(named(dotsOf({ library: 'more' }, INFO, without())), ['MORE']);
  assert.deepEqual(dotsOf({ library: 'music' }, INFO, without()), []);
});

// A record's copies in its panel, a line each (the owner, 2026-11-06).
const MP3_AND_FLAC = { copies: [copy('music', { format: 'MP3', kbps: 320, size: 92e6, plays: true }), copy('in', { format: 'FLAC', size: 239e6 })] };
const FLAC_LINE = { name: 'IN', colour: '#in', quality: 'FLAC', size: '239 MB', plays: false, playFrom: { library: 'in', label: 'Play from IN' } };
const marked = (lines: { name: string; plays: boolean }[]) => lines.filter((l) => l.plays).map((l) => l.name);

// Edit's right is the server's now (SCENARIOS-DC1 CN5): `decide()`, its rows in shared/policy.json, the record's one sheet offering
// Edit only where the server sends it. The same verdicts as the page's mayEdit had, read from the table; the first own copy's
// order (theirs came first, mine beside a main library's copy) is the domain's `edit_is_the_administrators_and_the_first_own_copys_owner`.
const policy = JSON.parse(readFileSync(new URL('../../shared/policy.json', import.meta.url), 'utf8')) as { viewers: string[]; rows: { state: string; action: string; answers: string[] }[] };
const edit = (state: string, viewer: string) => {
  const row = policy.rows.find((r) => r.state === state && /\bEdit\b/.test(r.action))!;
  return row.answers[policy.viewers.indexOf(viewer)];
};

test('an administrator may edit any record, and nobody else one in a main library or Incoming, a copy of their own beside it or not', () => {
  for (const admin of ['root', 'admin2']) {
    assert.equal(edit('had, MUSIC', admin), 'yes');
    assert.equal(edit("had only in OWN-A, alice's first", admin), 'yes');
  }
  for (const user of ['alice', 'bob', 'carol']) assert.equal(edit('had, MUSIC', user), 'no: right');
});

test("a record only in people's own music is the owner's of the copy added first", () => {
  assert.equal(edit("had only in OWN-A, alice's first", 'alice'), 'yes');
  assert.equal(edit("had only in OWN-A, alice's first", 'bob'), 'no: right', "not another's");
  assert.ok(!/\bmayEdit\b/.test(readFileSync(new URL('../src/lib/copiesRule.ts', import.meta.url), 'utf8')), 'the page decides it no more');
});

// The panel's use of the lines, read from the source, as the view does not run here.
const view = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');

test("a line's tap goes through the record's own Play and names its copy, as the menu's entry does", () => {
  assert.match(view, /onclick=\{\(\) => playCopy\(tap\.fields\?\.from \?\? ''\)\}/);
  assert.match(view, /playListedAlbum\(listedHere\.s\.id, listedHere\.a, library\)/);
});

test("where lines show, the details say no copy's quality and carry no dots, and without lines they say them as ever", () => {
  assert.match(view, /const heard = albumVersions\.length \|\| !h \|\| \(!h\.format && !h\.kbps\) \? \[\] : \[quality\(\{ format: h\.format, bitrate_kbps: h\.kbps \}\)\];/);
  assert.match(view, /\[length \? clockText\(length\) : null, h\?\.year, \.\.\.heard\]/);
  assert.match(view, /const headDots = \$derived\(albumVersions\.length \? \[\] : albumDots\);/);
  assert.match(view, /\{#each headDots as dot \(dot\.id\)\}/);
});

// RF10 (the review of runs 11 and 12, RA9, RA10; the owner's "writes nothing the sheet doesn't show"): a tap carries what its sheet
// showed, the copy named by its folder.
const { moveSheet, replaceShown } = await import('../src/lib/copiesRule.ts');

test("a move's and Copy to's tap carries its sheet: where it goes, how many files, and the copy's own folder", () => {
  const preview = { folder: 'A/Two Rooms', files: 12, from_dir: 'A/Two Rooms (FLAC)' };
  assert.deepEqual(moveSheet(preview), { folder: 'A/Two Rooms', files: 12, from_dir: 'A/Two Rooms (FLAC)' });
  assert.equal(moveSheet({ ...preview, folder: null }), undefined, 'refused: nothing to carry');
  assert.equal(moveSheet({ ...preview, from_dir: null }), undefined, 'no copy named');
  assert.equal(moveSheet(null), undefined);
});

test("Replace from someone's own music carries its sheet and the own copy's folder", () => {
  const swap = { folder: 'A - Album (2019)', tracks: 3, added: 0, files: 4, from_dir: 'A/Album (FLAC)' };
  assert.deepEqual(replaceShown(swap), { folder: 'A - Album (2019)', tracks: 3, added: 0, files: 4, from_dir: 'A/Album (FLAC)' });
  assert.deepEqual(replaceShown({ ...swap, from_dir: null }), { folder: 'A - Album (2019)', tracks: 3, added: 0, files: 4 }, 'the server says which copy is missing');
  assert.equal(replaceShown({ ...swap, folder: null }), undefined);
});

test('every move, copy and Replace tap sends its sheet', () => {
  // The record's one sheet (RS01) and several records' entries.
  const menu = readFileSync(new URL('../src/lib/sheet/Record.svelte', import.meta.url), 'utf8');
  const several = readFileSync(new URL('../src/lib/SeveralAlbums.svelte', import.meta.url), 'utf8');
  assert.match(menu, /await moveAlbum\(OWN, rid, from, into, year\.trim\(\) \|\| undefined, moveSheet\(keep\)\)/, "the record sheet's");
  assert.match(menu, /const shown = asks\.shown \? replaceShown\(swap\) : undefined;/, "Replace's");
  assert.match(several, /await moveAlbum\(x\.s\.id, x\.a\.id, x\.from, x\.to\.id, undefined, moveSheet\(p\)\)/, "a group's, each its own preview's");
});
