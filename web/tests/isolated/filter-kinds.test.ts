// What a Filter sheet offers for each kind of list, and whose filter it is (lib/filterKinds; 0.19.2, the owner 2026-12-07 and 12-10):
// every panel list has its own funnel (a record's tracks, a label's records had and not had), the sheet offering what its items
// can answer: the conditions the server judges them on, its kind's switches (the one table, lib/lists), the device's own left out
// where the list is no Library's. A panel's filter is temporary, a page's remembered.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

const { ARTIST_APPEARS, ARTIST_MISSING, ARTIST_RECORDS, LABEL_HAD, LABEL_NOT_HAD, answerable, panelKind, sheetOf, withoutSent } = await import('../../src/lib/filterKinds.ts');
const keys = (list: string) => sheetOf(list).switches.map((w) => w.key);

test("a record's panel offers its tracks' conditions and a track list's switches", () => {
  assert.equal(sheetOf('album').conditioned, true);
  assert.deepEqual(keys('album'), keys('playlist'), "a list of tracks' switches, as a playlist's");
});

test("a label's lists offer records' conditions and switches, not the device's own", () => {
  for (const list of [LABEL_HAD, LABEL_NOT_HAD]) {
    assert.equal(sheetOf(list).conditioned, true, list);
    assert.equal(sheetOf(list).items, 'record', `${list}: counted as records`);
    assert.deepEqual(keys(list), ['favourites', 'unplayed', 'topRated'], `${list}: the record kind's, Available offline not`);
    assert.equal(panelKind(list), true, `${list}: a panel's filter, temporary`);
  }
});

test("the pages' lists are as they were; crates have no conditions", () => {
  assert.equal(sheetOf('library').conditioned, true);
  assert.ok(keys('library').includes('here'), "the Library's Available offline");
  assert.equal(sheetOf('crates').conditioned, false);
  assert.equal(panelKind('library'), false);
});

// The Filter's North Star (2): the sheet offers only what the list's items can answer, from the server's answer (each axis with how
// many items have a value on it). A label's records not had have no files: their tempo, key and quality answer nothing.
const ax = (key: string, known: number) => ({ key, known });

test('a sheet offers only the axes some item of its list can answer', () => {
  const axes = [ax('year', 12), ax('bpm', 0), ax('type', 12), ax('key', 0), ax('favourite_album', 12)];
  assert.deepEqual(
    answerable(axes, []).map((a) => a.key),
    ['year', 'type', 'favourite_album'],
  );
});

test('an axis a condition is already on stays, its card still drawn', () => {
  assert.deepEqual(
    answerable([ax('bpm', 0), ax('year', 3)], ['bpm']).map((a) => a.key),
    ['bpm', 'year'],
  );
});

test('an empty list offers nothing to choose from', () => {
  assert.deepEqual(answerable([ax('year', 0), ax('genre', 0)], []), []);
});

// An artist's panel (0.19.2: every panel list its own funnel): their records, those they appear on, those the library lacks.
test("an artist's lists offer records' conditions and switches, not the device's own", () => {
  for (const list of [ARTIST_RECORDS, ARTIST_APPEARS, ARTIST_MISSING]) {
    assert.equal(sheetOf(list).conditioned, true, list);
    assert.equal(sheetOf(list).items, 'record', `${list}: counted as records`);
    assert.deepEqual(keys(list), ['favourites', 'unplayed', 'topRated'], `${list}: the record kind's, Available offline not`);
    assert.equal(panelKind(list), true, `${list}: a panel's filter, temporary`);
  }
});

test("an artist's records are asked with the libraries switched off, as their page reads them; the rest as before", () => {
  assert.equal(withoutSent({ kind: 'library' }), true);
  assert.equal(withoutSent({ kind: 'artist_records' }), true, "their page's cards are of the libraries switched on");
  for (const kind of ['artist_missing', 'label', 'playlist', 'album', 'crate'] as const) assert.equal(withoutSent({ kind }), false, kind);
});
