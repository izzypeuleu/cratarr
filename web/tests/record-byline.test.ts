// A record card's second line (the owner, 2026-12-20, by question: "Artist, then performers"): the record's artist, then a
// classical record's performers as CRD-3 caps them (at most two names and "+n"); the artist alone without performers. Every card
// names the record's artists, classical too (the owner, 11-21): Moby's "Reprise", classical by its genres, showed no Moby.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { recordByline } = await import('../src/lib/recordByline.ts');

test("the artist, then the performers: two at most and how many more", () => {
  assert.equal(recordByline({ artist: 'Brahms', performers: ['Kempff'] }), 'Brahms · Kempff', 'CRD-3, a composer the artist');
  assert.equal(recordByline({ artist: 'Moby', performers: ['Budapest Art Orchestra', 'Gavin Greenaway'] }), 'Moby · Budapest Art Orchestra · Gavin Greenaway');
  assert.equal(recordByline({ artist: 'Brahms', performers: ['Mutter', 'Orkis', 'Karajan', 'Berliner Philharmoniker'] }), 'Brahms · Mutter · Orkis +2');
});

test('no performers: the artist alone; no artist: said so', () => {
  assert.equal(recordByline({ artist: 'Moby', performers: [] }), 'Moby');
  assert.equal(recordByline({ artist: 'Moby' }), 'Moby');
  assert.equal(recordByline({ artist: null, performers: null }), 'Unknown artist');
  assert.equal(recordByline({ artist: null, performers: ['Kempff'] }), 'Unknown artist · Kempff');
});

test("the shelf's cards and rows draw this line", () => {
  const shelf = readFileSync(new URL('../src/lib/AlbumShelf.svelte', import.meta.url), 'utf8');
  assert.ok(shelf.includes("import { recordByline } from './recordByline';"));
  assert.ok(!/\.performers\?\.length \? \w+\.performers\.join/.test(shelf), 'never the performers alone');
});
