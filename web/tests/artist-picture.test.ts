// PIC: the server's one picture field (SCENARIOS-DC3 §6). PIC.2: every surface shows the field its answer carries (`picture`,
// generated ArtistPicture): the photo where it has one, the stand-in where it has none; none asks About for a photo flag, none
// shows a record's cover for an artist, none draws Cover's record mark for one. PIC.5: the address is the field's (versioned), the
// stand-in has none, and the page's "no cover" memory never holds an artist. DEL.2: PIC's list of the page's own ways, gone.
// The scan reads the page's sources (lib/generated left out); the pure part is lib/artistPicture's.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import type { ArtistPicture } from '../src/lib/generated/ArtistPicture';

const { pictureOf, isArtistPicture } = await import('../src/lib/artistPicture.ts');

const SRC = new URL('../src/', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8').replace(/\r\n/g, '\n');
const sources = new Map<string, string>();
(function walk(dir: string) {
  for (const e of readdirSync(new URL(dir, SRC), { withFileTypes: true })) {
    const path = dir + e.name;
    if (e.isDirectory()) {
      if (path !== 'lib/generated') walk(path + '/');
    } else if (/\.(svelte|ts)$/.test(e.name)) sources.set(path, read(path));
  }
})('');
const where = (re: RegExp) => [...sources].filter(([, t]) => re.test(t)).map(([p]) => p).sort();

test("PIC.2: an artist's picture is the field's address; the stand-in has none", () => {
  const sigur: ArtistPicture = { url: '/api/artists/ar-361/photo?v=4a252010469a34ad', source: 'theaudiodb', stand_in: false };
  const grouch: ArtistPicture = { stand_in: true };
  const rows: [string, ArtistPicture | null | undefined, string | null][] = [
    ['Sigur Rós: their photo, by its versioned address', sigur, '/api/artists/ar-361/photo?v=4a252010469a34ad'],
    ['Grouch: the stand-in, no address', grouch, null],
    ['no field (another server, an artist not here): none', undefined, null],
    ['null: none', null, null],
    ['a stand-in never shows an address', { url: '/api/artists/ar-351/photo?v=1', stand_in: true }, null],
  ];
  for (const [why, p, url] of rows) assert.equal(pictureOf(p), url, why);
});

test("PIC.5: an artist's picture is told apart from a cover, for the \"no cover\" memory", () => {
  const rows: [string, boolean][] = [
    ['/api/artists/ar-361/photo?v=4a252010469a34ad', true],
    ['/api/artists/ar-361/photo', true],
    ['/api/albums/cratarr/al-351/cover', false],
    ['/api/cover/cratarr/tr-1', false],
    ['/api/discover/artist/photo?name=Grouch', false],
  ];
  for (const [src, is] of rows) assert.equal(isArtistPicture(src), is, src);
  assert.match(read('lib/coverFailures.svelte.ts'), /isArtistPicture\(src\)/, 'coverFailures keeps no "no cover" for an artist');
});

test('PIC.2, DEL.2: no surface picks an artist\'s picture of its own', () => {
  assert.deepEqual(where(/artistPhotoUrl\b/), [], 'artistPhotoUrl gone: an unversioned address picked by the page');
  // Device mode's search builds the address from the device index, which carries no picture yet (PIC's report: a column in the
  // index, a rules owner's). Named here, so no other place does.
  assert.deepEqual(where(/\/api\/artists\/\$\{[^}]*\}\/photo/), ['lib/deviceReads.ts'], "an artist's photo address built in the page");
  const pv = read('lib/PlaylistView.svelte');
  assert.doesNotMatch(pv, /photo \? \[photo\] : covers/, "PV heroArt's artist branch: never the record covers' fallback");
  assert.doesNotMatch(pv, /newest album's cover/, "the artist page's picture is never their newest album's cover");
  assert.doesNotMatch(pv, /\.photo && \w+\.id/, 'none asks About for a photo flag');
  const home = read('lib/ArtistsToExplore.svelte');
  assert.doesNotMatch(home, /albumCoverUrl\('cratarr', x\.albums\[0\]\)/, "ArtistsToExplore: never the first album's cover for an artist");
  assert.match(home, /pictureOf\(x\.picture\)/, "ArtistsToExplore: Home's row's field");
  assert.match(read('lib/RelatedArtists.svelte'), /a\.id \? pictureOf\(a\.picture\)/, 'RelatedArtists: a row the library has reads its field, never Discover\'s by name');
  assert.match(read('lib/generated/ExploredArtist.ts'), /export type ExploredArtist = \{[^}]*picture\??: ArtistPicture/, "Home's rows carry the field");
  assert.match(read('lib/generated/Related.ts'), /export type Related = \{[^}]*picture\??: ArtistPicture/, 'related rows carry the field');
  assert.match(read('lib/composers.ts'), /picture\?: ArtistPicture/, 'a composer carries the field');
});

test("PIC.2: an artist's stand-in is never Cover's record mark, and a chip always has its picture", () => {
  const cover = read('lib/Cover.svelte');
  assert.match(cover, /artist\?: boolean/, "Cover draws an artist's stand-in");
  const results = read('lib/GlobalResults.svelte');
  assert.match(results, /<Cover src=\{row \? row\.cover : \(it\.cover \?\? null\)\} artist=\{it\.kind === 'artist'\} \/>/, "search's artist rows: the artist's stand-in");
  const pv = read('lib/PlaylistView.svelte');
  assert.match(pv, /<span class="chip-art"><Cover src=\{by\?\.photo \?\? null\} artist \/><\/span>/, "a record's chips: each its picture, or the stand-in");
  assert.match(pv, /<span class="chip-art"><Cover src=\{heroArt\[0\] \?\? null\} artist \/><\/span>/, "the All-tracks chip: the artist's picture, or the stand-in");
  assert.match(pv, /<Cover src=\{null\} artist=\{!!artist\} \/>/, "an artist's header with no picture: the artist's stand-in");
});
