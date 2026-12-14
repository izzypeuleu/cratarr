// The artist page's open (SCENARIOS-DC3 REL.8, its page half; SCENARIOS-LOOKUPS LK.D3, LK.D4): the page sends one
// `POST /api/artists/open { artist }` per opening of an artist here, for every account but the reading key, whose key only reads (GF's
// CP6, CN1's H1: it is offered no action that changes anything, so its entity says it); never for an artist known by name alone.
// REL.9: the Discogs facts are asked by the artist's id (`?id=`), the stored facts of that artist, never a name's.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const open = (await import('../src/lib/entityOpen.ts')) as Record<string, any>;
const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

const ALICE = [
  { method: 'GET', name: 'play' },
  { method: 'POST', name: 'favourite' },
];
const KEY = [
  { method: 'GET', name: 'play' },
  { method: 'GET', name: 'shuffle' },
];

test('REL.8: one open per opening of an artist here, none for the reading key, none by name, none before the entity answers', () => {
  assert.equal(typeof open.openDue, 'function', 'lib/entityOpen.openDue');
  const rows: [string | null, string | null, typeof ALICE | null, boolean, string][] = [
    [null, 'ar-361', ALICE, true, "alice opens ar-361: its open"],
    ['ar-361', 'ar-361', ALICE, false, 'the same opening: none more (a rename told, a heart)'],
    ['ar-361', 'ar-231', ALICE, true, 'another artist opened: its own'],
    [null, 'ar-361', KEY, false, 'the reading key: none'],
    [null, null, ALICE, false, 'an artist known by name alone: none'],
    [null, 'ar-361', null, false, 'before the entity answers: none yet'],
  ];
  for (const [opened, id, actions, due, why] of rows) assert.equal(open.openDue(opened, id, actions), due, why);
});

test("REL.8: the artist's page sends its open through the one rule, the answer's artist counted as opened", () => {
  const view = source('PlaylistView.svelte');
  assert.match(view, /if \(!openDue\(openedArtist, id, artistEntity\.shown\?\.entity\?\.actions \?\? null\)\) return;/);
  assert.match(view, /void openArtistHere\(id, \(to\) => \(openedArtist = to\)\);/);
});

test('REL.9: the Discogs facts are asked by the artist\'s id', () => {
  assert.match(source('api.ts'), /export const getArtistDiscogs = \(name: string, mbid\?: string \| null, id\?: string \| null\) =>\s*quietly<ArtistDiscogs>\(`\/api\/artists\/discogs\?\$\{new URLSearchParams\(\{ name, \.\.\.\(id \? \{ id \} : \{\}\), \.\.\.\(mbid \? \{ mbid \} : \{\}\) \}\)\}`\);/);
  assert.match(source('ArtistBody.svelte'), /getArtistDiscogs\(n, m, i\)/);
});
