// A record's Edit (lib/recordEdit; 0.13, per-record overrides): what one record or several show (shared or mixed, set
// by hand or found), and what Save sends: only what changed, null to go back to what Cratarr finds.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { classicalChoiceOf, classicalOfChoice, editableOf, isSecondary, sharedOf, shownOf, toSend, wordsOfView, yearChoices, yearOf } = await import('../src/lib/recordEdit.ts');

const rec = (o: Partial<ReturnType<typeof editableOf>> = {}) => ({ type: 'album', secondary: [], year: 1994, genres: ['Jazz'], classical: false, styles: [], moods: [], tags: [], set: [], ...o });

test('several records share a value or are mixed; set by hand when any has it set', () => {
  const two = [rec(), rec({ type: 'ep', set: ['type'] })];
  assert.deepEqual(sharedOf(two, 'type'), { value: null, mixed: true, set: true });
  assert.deepEqual(sharedOf(two, 'year'), { value: 1994, mixed: false, set: false });
  // Lists compare as sets.
  assert.deepEqual(sharedOf([rec({ genres: ['A', 'B'] }), rec({ genres: ['B', 'A'] })], 'genres').mixed, false);
});

test('Save sends only what changed: a value to set, null to reset what is set, nothing for a no-op', () => {
  const one = [rec({ type: 'ep', set: ['type'] })];
  assert.deepEqual(toSend(one, {}), {});
  // Setting what it already has set by hand changes nothing.
  assert.deepEqual(toSend(one, { type: 'ep' }), {});
  assert.deepEqual(toSend(one, { type: 'single' }), { type: 'single' });
  // A reset of a field set by hand goes; of one none has set, it does not.
  assert.deepEqual(toSend(one, { type: null, year: null }), { type: null });
  // Pinning the value Cratarr found is a change (it was not set by hand).
  assert.deepEqual(toSend([rec()], { year: 1994 }), { year: 1994 });
  // A list is sent once each.
  assert.deepEqual(toSend([rec()], { genres: ['Jazz', 'Jazz', 'Soul'] }), { genres: ['Jazz', 'Soul'] });
});

test('several: a mixed field left alone unless changed; changed, it goes to all', () => {
  const two = [rec({ year: 1990 }), rec({ year: 1991 })];
  assert.deepEqual(toSend(two, {}), {});
  assert.deepEqual(toSend(two, { year: 1995 }), { year: 1995 });
  // One of them set by hand already to it, the other not: still sent.
  assert.deepEqual(toSend([rec({ year: 1995, set: ['year'] }), rec({ year: 1995 })], { year: 1995 }), { year: 1995 });
});

test('what a row shows: the draft where changed (a reset as found), else what they share', () => {
  const one = [rec({ type: 'ep', set: ['type'] })];
  assert.equal(shownOf(one, { type: null }, 'type').reset, true);
  assert.deepEqual(shownOf(one, { type: 'single' }, 'type'), { value: 'single', mixed: false, set: true, reset: false });
  assert.deepEqual(shownOf(one, {}, 'type'), { value: 'ep', mixed: false, set: true, reset: false });
});

test('classical: auto unless marked; marked yes or no; mixed where some differ', () => {
  assert.equal(classicalChoiceOf([rec({ classical: true })], {}), 'auto');
  assert.equal(classicalChoiceOf([rec({ classical: true, set: ['classical'] })], {}), 'yes');
  assert.equal(classicalChoiceOf([rec({ classical: false, set: ['classical'] })], {}), 'no');
  assert.equal(classicalChoiceOf([rec({ classical: true, set: ['classical'] }), rec()], {}), '');
  assert.equal(classicalChoiceOf([rec()], { classical: true }), 'yes');
  assert.equal(classicalChoiceOf([rec({ set: ['classical'] })], { classical: null }), 'auto');
  assert.equal(classicalOfChoice('auto'), null);
  assert.equal(classicalOfChoice('no'), false);
});

test("a listed record read: its set fields, a 0.10 classical mark as set; a year typed", () => {
  const r = editableOf({ type: 'single', secondary: ['live'], year: 2001, classical: true, classical_mark: 'classical', set: ['type'] });
  assert.deepEqual(r.set, ['type', 'classical']);
  assert.equal(r.genres, null);
  assert.equal(editableOf({ year: null }).type, null);
  assert.equal(yearOf(' 1977 '), 1977);
  assert.equal(yearOf('77'), null);
  assert.equal(yearOf('19.5'), null);
});

test("only MusicBrainz's twelve secondary types are offered and sent", () => {
  assert.equal(isSecondary('dj-mix'), true);
  assert.equal(isSecondary('audio drama'), true);
  assert.equal(isSecondary('Live'), false);
  assert.equal(isSecondary('bootleg'), false);
});

test("the words' hand layer (decision 0097): styles, moods and tags set and reset as genres are", () => {
  const one = [rec({ styles: ['Hard Bop'], set: ['styles'] })];
  assert.deepEqual(toSend(one, { styles: ['Hard Bop', 'Cool', 'Cool'] }), { styles: ['Hard Bop', 'Cool'] });
  assert.deepEqual(toSend(one, { styles: null, tags: null }), { styles: null });
  assert.deepEqual(toSend(one, { moods: ['calm'] }), { moods: ['calm'] });
  // One record's words from its view: each kind's words, genre from `genres` only where the view has none.
  const v = { genres: ['Jazz'], words: { kinds: [{ kind: 'style', words: [{ word: 'Hard Bop' }] }, { kind: 'tag', words: [{ word: 'late night' }] }] } };
  assert.deepEqual(wordsOfView(v), { genres: [], styles: ['Hard Bop'], moods: [], tags: ['late night'] });
  assert.deepEqual(wordsOfView({ genres: ['Jazz'] }).genres, ['Jazz']);
  const r = editableOf({ year: 2001 }, wordsOfView(v));
  assert.equal(r.tags?.[0], 'late night');
  assert.equal(editableOf({ year: 2001 }).moods, null);
});


// VR39, OQ-VR-9 (c): while a record's year has versions and none is chosen, Edit's Year offers each as a choice, by the sources that
// give it ("2014 · MusicBrainz"); choosing one is the hand's fact. The Head shows no year until then (record-sheet.test.ts).
test("Edit's Year offers the year's versions while none is chosen", async () => {
  const versions = [
    { value: 2014, by: ['musicbrainz', 'bandcamp'] },
    { value: 2015, by: ['discogs'] },
  ];
  assert.deepEqual(yearChoices(versions), [
    { value: '2014', label: '2014 · MusicBrainz, Bandcamp' },
    { value: '2015', label: '2015 · Discogs' },
  ]);
  assert.deepEqual(yearChoices([]), [], 'no versions, no choice: the year is typed as today');
  const { readFileSync } = await import('node:fs');
  const edit = readFileSync(new URL('../src/lib/RecordEdit.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.match(edit, /<ChoiceList label="Year" options=\{yearChoices\(yearVersions\)\}/, 'the versions as choices, in the existing ChoiceList');
  assert.match(edit, /onchange=\{\(v\) => \(\(draft\.year = Number\(v\)\), \(step = 'rows'\)\)\}/, "a choice is the hand's year");
  const sheet = readFileSync(new URL('../src/lib/sheet/Record.svelte', import.meta.url), 'utf8');
  assert.ok(sheet.includes('yearVersions={e?.properties.year.value === null ? e.properties.year.versions : []}'), 'RS01 passes the versions while none is chosen');
});

// COU.13 (d) (SCENARIOS-COUPLING.md COU.13, OQ-COU-2 (a)): "root sets the title 'Night Ferry' in the record's Edit, a hand fact with
// Reset (record_overrides), shown on every surface"; the files' ALBUM stays as it is. The server takes `title` in the overrides
// (DC1a.3b). One record's Edit only: a title is a record's own.
test("COU.13 (d): a record's title set by hand in its Edit, with Reset; sent only when changed", async () => {
  const typo = editableOf({ title: 'Night Fery', type: 'album', year: 2014, set: [] } as never);
  assert.equal((typo as { title?: string | null }).title, 'Night Fery', "the record's title as it is now");
  assert.deepEqual(toSend([typo], { title: 'Night Ferry' } as never), { title: 'Night Ferry' });
  assert.deepEqual(toSend([typo], { title: 'Night Fery' } as never), { title: 'Night Fery' }, 'pinning the found one is a change');
  const fixed = editableOf({ title: 'Night Ferry', type: 'album', year: 2014, set: ['title'] } as never);
  assert.deepEqual(toSend([fixed], { title: 'Night Ferry' } as never), {}, 'set by hand to it already');
  assert.deepEqual(toSend([fixed], { title: null } as never), { title: null }, 'Reset: back to what Cratarr finds');
  assert.deepEqual(toSend([typo], { title: null } as never), {}, 'a reset of what none has set');
  const { titleOf } = (await import('../src/lib/recordEdit.ts')) as unknown as { titleOf?: (t: string) => string | null };
  assert.equal(titleOf?.('  Night Ferry '), 'Night Ferry');
  assert.equal(titleOf?.('   '), null, 'no title, nothing to set');
  const sheet = readFileSync(new URL('../src/lib/RecordEdit.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.ok(sheet.includes('{#if albums.length === 1}<Item name="Title" line={lineOf(titleShown)}'), "one record's Edit has a Title row");
  assert.ok(sheet.includes("{#if anySet('title')}<MenuEntry icon=\"reset\" label={FOUND} onclick={() => reset('title')} />{/if}"), 'with its Reset');
});
