// The View sheet's card editor (APP-2, its 0.18.12 cut; the owner, 2026-12-03 and 2026-12-07): the Library's row and tile each a card
// of chips placed by hand, a chip in the tray hidden, each with a Reset to default; the defaults today's look; Basic and Advanced the
// Basic or Advanced (this device's, the page's or the panel's), the editor at Advanced; on svelte-dnd-action.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const c = (await import('../src/lib/cardLayout.ts')) as typeof import('../src/lib/cardLayout.ts');
const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("the defaults are today's row and tile; the rest is in the tray", () => {
  assert.deepEqual(c.DEFAULTS.rows, { title: ['dots', 'year'], artist: ['playing'], lines: [['tracks', 'quality', 'added', 'genres']], cover: { upperRight: 'play' } });
  assert.deepEqual(c.DEFAULTS.grid, { title: ['dots'], artist: [], lines: [], cover: { upperRight: 'play' } });
  assert.deepEqual(c.tray(c.DEFAULTS.rows), ['heart', 'length', 'type', 'plays', 'lastPlayed', 'rating']);
  assert.deepEqual(c.tray(c.DEFAULTS.grid), ['year', 'playing', 'heart', 'tracks', 'quality', 'added', 'genres', 'length', 'type', 'plays', 'lastPlayed', 'rating']);
});

test('a chip moved: taken from where it was, put where it went, in order', () => {
  const card = c.withZone(c.DEFAULTS.rows, 'rows', { line: 0 }, ['tracks', 'year', 'quality', 'added', 'genres']);
  assert.deepEqual(card.title, ['dots'], 'taken from the title');
  assert.deepEqual(card.lines, [['tracks', 'year', 'quality', 'added', 'genres']]);
  assert.deepEqual(c.withZone(c.DEFAULTS.rows, 'rows', 'artist', ['playing', 'length']).artist, ['playing', 'length'], 'from the tray');
});

test('a drop above, between or below the lines makes a new line; a line left empty goes', () => {
  const below = c.withZone(c.DEFAULTS.rows, 'rows', { newLine: 1 }, ['genres']);
  assert.deepEqual(below.lines, [['tracks', 'quality', 'added'], ['genres']]);
  const above = c.withZone(below, 'rows', { newLine: 0 }, ['length']);
  assert.deepEqual(above.lines, [['length'], ['tracks', 'quality', 'added'], ['genres']]);
  const emptied = c.withZone(above, 'rows', { line: 1 }, ['genres', 'tracks', 'quality', 'added']);
  assert.deepEqual(emptied.lines, [['length'], ['genres', 'tracks', 'quality', 'added']], 'the line it left is gone');
});

test('a chip in the tray is hidden; one that may not go somewhere stays where it was', () => {
  const hidden = c.withZone(c.DEFAULTS.rows, 'rows', 'tray', ['year']);
  assert.deepEqual(hidden.title, ['dots']);
  assert.ok(c.tray(hidden).includes('year'));
  assert.equal(c.fits('rows', { cover: 'upperRight' }, 'play'), true);
  assert.equal(c.fits('rows', { cover: 'lowerLeft' }, 'heart'), true);
  assert.equal(c.fits('rows', { cover: 'middle' }, 'year'), false, 'the cover holds what acts on it');
  assert.equal(c.fits('rows', { line: 0 }, 'play'), false, "the play button is the cover's");
  assert.equal(c.fits('grid', 'title', 'year'), false, "a tile's title holds its dots only");
  assert.deepEqual(c.withZone(c.DEFAULTS.rows, 'rows', { cover: 'upperRight' }, ['play', 'year']), c.DEFAULTS.rows, 'year stays beside the title');
});

test('a card as kept is made sound', () => {
  assert.deepEqual(c.cardOf(undefined, 'rows'), c.DEFAULTS.rows);
  assert.deepEqual(c.cardOf('x', 'grid'), c.DEFAULTS.grid);
  assert.deepEqual(
    c.cardOf({ title: ['dots', 'nope', 'dots'], artist: ['play'], lines: [[], ['year', 'tracks'], ['year']], cover: ['play', 'genres'] }, 'rows'),
    { title: ['dots'], artist: [], lines: [['year', 'tracks']], cover: { upperRight: 'play' } },
  );
});

test('wired: the View sheet shows the account\'s one Basic and Advanced, the editor at Advanced for rows and the grid', () => {
  const v = source('ViewSheet.svelte');
  // The account's mode through its one writer (lib/settings/basic's chooseMode, 0.19's pill), never a switch of the sheet's own.
  // The page's mode where it serves a page, the panel's where it serves the panel's list (0.19.1, 2026-12-08).
  assert.ok(v.includes("const where = $derived<ModeWhere>(page ? 'page' : 'panel');"));
  assert.match(v, /end=\{\{ icon: 'advanced', label: 'Advanced', on: modeChosen\(where\) === 'advanced', onclick: \(\) => chooseMode\(where, modeChosen\(where\) === 'advanced' \? 'basic' : 'advanced'\) \}\}/);
  assert.match(v, /\{#if modeChosen\(where\) === 'advanced' && \(layoutNow === 'rows' \|\| layoutNow === 'grid'\)\}\n\s*<CardEditor layout=\{layoutNow\} \/>/);
  assert.doesNotMatch(v, /viewAdvanced|viewLevel/, 'no second switch');
  const e = source('CardEditor.svelte');
  assert.match(e, /from 'svelte-dnd-action'/);
  assert.match(e, /Reset to default/);
  assert.match(e, /delete prefs\.albumCards\[layout\]/);
  const shelf = source('AlbumShelf.svelte');
  assert.match(shelf, /const card = \$derived\(cardOf\(prefs\.albumCards\[cardLayout\], cardLayout\)\)/);
  assert.match(shelf, /<CardChip /);
  assert.match(source('prefs.svelte.ts'), /albumCards: Partial<Record<CardLayout, unknown>>;/);
});
