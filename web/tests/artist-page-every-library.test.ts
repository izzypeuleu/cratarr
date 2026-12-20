// The artist page ignores the libraries' switch (0.19.7, the owner, 2026-12-18, by question: "When viewing an artist the switch
// should not control that so it is a bug"): a whole exception, as New for you and Grave digging are. Their page lists every
// record of theirs, and plays every one: Play, Shuffle, Play next, Add to queue and Radio from their header, their menus, a pick
// out of reach; their header's entity counts them all. A list of artists elsewhere (search's rows) keeps the switch.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("the artist page's list reads every library", () => {
  const view = source('PlaylistView.svelte');
  assert.match(view, /: artistView\(ar\.source, ar\.name\)\)\.then\(/, 'their view, no switch');
  // Their cards' filter (`artist_records`) is asked without the switch too: tests/isolated/filter-kinds.
});

test('playing an artist takes every record', () => {
  assert.doesNotMatch(source('play.svelte.ts'), /what\.kind === 'artist'\) return \{ \.\.\.what, \.\.\.\(hiddenLibraries/, 'the pick: no without');
  assert.match(source('away.svelte.ts'), /const v = await artistView\(what\.source, what\.name\);/, 'out of reach, the same');
  assert.match(source('ArtistRowMenu.svelte'), /artistView\(source, id \?\? name\)\.then\(/, "an artist's menu reads them all");
  const view = source('PlaylistView.svelte');
  assert.match(view, /within: a \? \{ kind: 'artist', source: a\.source, name: artistName, \.\.\.byId\(\) \} : null,/, 'Radio within them all');
});

test("the header's entity counts every library; a row of artists keeps the switch", () => {
  const cache = source('cache.svelte.ts');
  assert.match(cache, /export const artistPagePlace = \(\): Place => ARTIST_PLACE;/);
  assert.match(cache, /return id \? \{ id, place: artistPagePlace\(\) \} : null;/, "the page's and a chip's");
  assert.match(cache, /const place = artistPlace\(\);/, "a list's rows: the switch");
});
