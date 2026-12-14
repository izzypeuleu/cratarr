// 0.19.4 (the owner, 2026-12-11, by question: "a card opens its record"): a Discover card with only MusicBrainz and ListenBrainz
// (Concrete and Glass, Tropidélico) opened no record, only its menu. Its tap opens as search's does (lib/albums' openNotHad): its
// record made from its release group first (W9), its Bandcamp album where it has no release group; neither, its menu. A long-press
// is always the menu.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { cardOpenable, howToOpen } = await import('../src/lib/openRecord.ts');

const card = (x: { release_group?: string | null; bandcamp?: string | null; year?: number | null }) => ({
  album: 'Concrete and Glass', artist: 'Tropidélico', year: x.year ?? null, release_group: x.release_group ?? null, bandcamp: x.bandcamp ?? null,
});
const RG = '0e1f0000-0000-4000-8000-000000000123';
const PAGE = 'https://tropidelico.bandcamp.com/album/concrete-and-glass';

test('a card with a release group makes its record, its Bandcamp page carried along', () => {
  assert.deepEqual(howToOpen(cardOpenable(card({ release_group: RG, bandcamp: PAGE, year: 2024 }))), {
    open: { release_group: RG, title: 'Concrete and Glass', artist: 'Tropidélico', year: 2024, bandcamp: PAGE },
  });
  assert.deepEqual(howToOpen(cardOpenable(card({ release_group: RG }))), { open: { release_group: RG, title: 'Concrete and Glass', artist: 'Tropidélico' } });
});

test('a card with only its Bandcamp page opens its Bandcamp album; with neither, nothing (its menu)', () => {
  assert.deepEqual(howToOpen(cardOpenable(card({ bandcamp: PAGE }))), { bandcamp: PAGE });
  assert.equal(howToOpen(cardOpenable(card({}))), null);
});

test("a card's tap opens as search's does, its menu where nothing opens; a long-press is its menu", () => {
  const page = readFileSync(new URL('../src/Discover.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.match(page, /openNotHad\(cardOpenable\(a\)\)/, 'through openNotHad, as search');
  assert.match(page, /howToOpen\(cardOpenable\(a\)\) \? /, 'a card nothing opens: its menu');
  assert.match(page, /use:longpress=\{\(\) => \(opened = a\)\}/, 'the long-press keeps the menu');
});
