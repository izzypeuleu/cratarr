// An artist's entity counts by the viewer's switched-on libraries (0.18.12, the chips' (a)): the page asks for it with the switch's
// `without`, as the lists' and the record's requests carry it, so its "Nothing by" and its relations' `had` leave the libraries
// switched off out; under that place's own epoch in the one cache.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("the artist's GET carries the switch's without", () => {
  const api = source('api.ts');
  assert.match(api, /export function getArtistEntity\(id: string, place: \{ without\?: readonly string\[\] \}\)/);
  assert.match(api, /for \(const w of place\.without \?\? \[\]\) q\.append\('without', w\);\n\s*return quietly<import\('\.\/generated\/ArtistEntity'\)\.ArtistEntity>\(`\/api\/artists\/\$\{encodeURIComponent\(id\)\}\$\{q\.size \? `\?\$\{q\}` : ''\}`\)/);
});

test('the one cache asks under the place, the switch in it', () => {
  const cache = source('cache.svelte.ts');
  assert.match(cache, /new ArtistCache\(\(id, place\) => getArtistEntity\(id, place\), goneOf\)/);
  assert.match(cache, /export const artistPlace = \(\): Place => \(\{ \.\.\.ARTIST_PLACE, without: hiddenLibraries\(\) \?\? \[\] \}\);/);
  // The artist page and a chip ignore it (0.19.7, tests/artist-page-every-library): a row of artists keeps it.
  assert.match(cache, /const place = artistPlace\(\);/);
  assert.doesNotMatch(cache, /artists\.watch\(id, ARTIST_PLACE/, "a row's artist under the switch too");
});
