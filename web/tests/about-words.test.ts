// 0.18.4: a record's About showed its Genres and Styles as its header does; 0.18.5 (the owner 2026-12-02, "Only what's not
// above"): its header shows them, About only Discogs' styles the header does not. Was: (decision 0097's one store; the 26 genres, the rest
// styles, GEN). The owner 2026-12-02: "Rising Sun, Falling Coconut EP"'s About said Genres "Deep House" (its tracks' tags)
// while its header said Genre Dance, Electronic and Style Deep House, House. A page with no record's words (another
// server's album, a Bandcamp page) keeps its list's genres. Discogs' styles not shown already follow.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { aboutWords } = await import('../src/lib/recordPage.ts');

const kind = (k: string, words: string[]) => ({ kind: k, hand: false, words: words.map((word) => ({ word, sources: [] })) });
const rising = { kinds: [kind('genre', ['Dance', 'Electronic']), kind('style', ['Deep House', 'House']), kind('mood', ['Warm'])] };

test("a record with words: About shows none of its header's words", () => {
  assert.deepEqual(aboutWords(rising as never, ['Deep House'], []), { genres: [], styles: [] });
});

test("Discogs' styles the header does not show follow, each once, compared by the key", () => {
  assert.deepEqual(aboutWords(rising as never, [], ['house', 'Minimal', 'Electronic', 'minimal']), { genres: [], styles: ['Minimal'] });
  const dnb = { kinds: [kind('style', ['Drum & Bass'])] };
  assert.deepEqual(aboutWords(dnb as never, [], ['Drum n Bass', 'Jungle']), { genres: [], styles: ['Jungle'] }, 'Drum n Bass is Drum & Bass');
});

test("no record's words: the list's genres, as before", () => {
  assert.deepEqual(aboutWords(null, ['Dub', 'Reggae'], ['Roots Reggae', 'dub']), { genres: ['Dub', 'Reggae'], styles: ['Roots Reggae'] });
  assert.deepEqual(aboutWords({ kinds: [kind('mood', ['Warm'])] } as never, ['Dub'], []), { genres: ['Dub'], styles: [] }, 'words with neither genre nor style');
});

test("the record page's Abouts pass the record's words", () => {
  const page = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  assert.equal((page.match(/<AlbumAbout [^>]*words=\{albumHead\.words\}/g) ?? []).length, 2);
  const about = readFileSync(new URL('../src/lib/AlbumAbout.svelte', import.meta.url), 'utf8');
  assert.match(about, /aboutWords\(words, genres, discogs\?\.styles \?\? \[\]\)/);
  assert.match(about, /listRows\(\{ genre: shown\.genres, style: shown\.styles, tag: more\?\.tags \}\)/);
});
