// Editions of one album (F12.1; the owner: "One card, 2 editions"): a card standing for several editions says how many on its
// line (the artist page, search's Records, a label page); the album page lists each edition with its track count and copies,
// each opening its record. Display only: the records stay two (Q8). What the pages draw is read from the source.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { editionsMark, withEditions } = await import('../src/lib/recordPage.ts');
const { rowLine } = await import('../src/lib/labelPage.ts');

const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const copy = (library: string, format: string | null) => ({ library, format }) as never;
const INFO = [
  { id: 'music', name: 'Music' },
  { id: 'incoming', name: 'Incoming' },
];
// Applescal's "A Slave's Commitment" (the finding): Music's 10-track MP3, and Incoming's 12-track FLAC of its release group.
const SLAVES = [
  { album: 'al-1296', tracks: 10, copies: [copy('music', 'MP3')] },
  { album: 'al-3095', tracks: 12, copies: [copy('incoming', 'FLAC')] },
];

test('a card standing for two editions is marked "2 editions" with its line piece; one edition, no mark', () => {
  assert.equal(editionsMark(2), '2 editions');
  assert.equal(editionsMark(3), '3 editions');
  for (const n of [undefined, null, 0, 1]) assert.equal(editionsMark(n), null, String(n));
  const card = source('AlbumCard.svelte');
  assert.match(card, /\{:else\}\{#if album\.year\}<span class="year">\{album\.year\}<\/span>\{\/if\}\{#if editionsMark\(album\.editions\)\}<span class="year">\{editionsMark\(album\.editions\)\}<\/span>\{\/if\}\{\/if\}/);
  // A listed album says it in the server's type (ListedAlbum, F12.1); none where one.
  assert.match(source('generated/ListedAlbum.ts'), /How many editions of one album this card stands for, its own among them \(F12\.1[\s\S]*?\*\/\neditions\?: number \| null,/);
});

test("search's Records and a label page's rows say it on their line", () => {
  assert.equal(withEditions('Applescal · 2012', 2), 'Applescal · 2012 · 2 editions');
  assert.equal(withEditions('Applescal · 2012', undefined), 'Applescal · 2012');
  assert.equal(withEditions(null, 2), '2 editions');
  assert.equal(rowLine({ title: "A Slave's Commitment", credit: 'Applescal', year: 2012, had: true, editions: 2 }), 'Applescal · 2012 · 2 editions');
  assert.equal(rowLine({ title: "A Slave's Commitment", credit: 'Applescal', year: 2012, had: true }), 'Applescal · 2012');
  const results = source('GlobalResults.svelte');
  assert.match(results, /\{@const line = withEditions\(it\.sub, it\.editions\)\}/);
  assert.match(results, /\{#snippet sub\(\)\}\{line\}\{#if it\.composers\?\.length\}<span class="why">\{line \? ' · ' : ''\}/);
});
