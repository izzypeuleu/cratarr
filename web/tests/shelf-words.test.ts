// What an artist's shelf filter finds an album by (SCENARIOS-PF PF.5): whatever its line shows. A classical record's
// performers are its byline, so "Orkis" keeps Mutter / Orkis on Brahms's shelf.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { shelfWords } = await import('../src/lib/search.ts');

test('a classical record on an artist shelf is kept by its performer', () => {
  const record = {
    artist: 'Johannes Brahms',
    title: 'Violin Sonatas',
    composers: [{ name: 'Johannes Brahms' }],
    performers: ['Anne-Sophie Mutter', 'Lambert Orkis'],
  };
  assert.deepEqual(shelfWords(record), ['Johannes Brahms', 'Violin Sonatas', 'Johannes Brahms', 'Anne-Sophie Mutter', 'Lambert Orkis']);
  assert.deepEqual(shelfWords({ artist: null, title: 'Untitled' }), [null, 'Untitled']);
});

test("the shelf's filter matches those words", () => {
  const shelf = readFileSync(new URL('../src/lib/AlbumShelf.svelte', import.meta.url), 'utf8');
  assert.match(shelf, /matchesSearch\(\.\.\.shelfWords\(a\)\)/);
});
