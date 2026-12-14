// One way to match words (plans.md, 0.19's changes): the three fields that matched on their own, each a lowercase `includes`
// (Find a word in a crate's menu, the filter's words step, a module's search in the visuals), find as every search finds,
// through the shared matcher (lib/search, lib/matcher: separators, aliases, typos, trigram likeness), and a genre by the
// other names the server's search knows it by (the rules crate's built-in groups, from the matcher's module). Red first:
// today's `includes` finds none of these.
import { test } from 'node:test';
import assert from 'node:assert/strict';

await import('./with-matcher.ts');
const { wordsFound, genreAliases } = await import('../src/lib/search.ts');

const GENRES = ['Hip-Hop', 'Drum and Bass', 'Ambient', 'Jazz', 'Rhythm and Blues'];
const found = (typed: string) => wordsFound(typed, GENRES, (g) => g, genreAliases);

test('separators aside: "hip hop" finds Hip-Hop', () => {
  assert.ok(found('hip hop').includes('Hip-Hop'), found('hip hop').join(', '));
  assert.ok(found('hiphop').includes('Hip-Hop'), found('hiphop').join(', '));
});

test("a genre's built-in other names, as the server's search reads them: DnB finds Drum and Bass, RnB Rhythm and Blues", () => {
  assert.ok(genreAliases('Drum and Bass').includes('DnB'), `from the matcher's module: ${genreAliases('Drum and Bass').join(', ')}`);
  assert.ok(found('dnb').includes('Drum and Bass'), found('dnb').join(', '));
  assert.ok(found('rnb').includes('Rhythm and Blues'), found('rnb').join(', '));
  assert.deepEqual(genreAliases('Jazz'), [], 'a word in no group has none');
});

test('a misspelling finds its word', () => {
  assert.ok(found('ambiant').includes('Ambient'), found('ambiant').join(', '));
});

test('nothing typed finds every word in its order; a stranger finds none of them', () => {
  assert.deepEqual(found(''), GENRES);
  assert.deepEqual(found('   '), GENRES);
  assert.deepEqual(found('polka'), []);
});

test("an item's texts are one name: a module found by its label, or by its kind's word", () => {
  const modules = [{ label: 'Low-pass filter' }, { label: 'Beat' }];
  const hits = wordsFound('low pass', modules, (m) => [m.label, 'Module']);
  assert.deepEqual(hits.map((m) => m.label), ['Low-pass filter']);
});
