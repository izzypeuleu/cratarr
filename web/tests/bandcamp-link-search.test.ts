// A Bandcamp album link pasted in search opens that album's Bandcamp view (Preview, Want), as a card found there does
// (0.19.7, the owner, 2026-12-17, by question): the link read as its page, the view opened over the panel, the words gone;
// on a paste, or on Enter for one typed.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { bandcampAlbumOf } = await import('../src/lib/bandcampPreview.ts');
const source = (file: string) => readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("a Bandcamp album link reads as its page; anything else as none", () => {
  const page = 'https://thieverycorporation.bandcamp.com/album/the-mirror-conspiracy';
  assert.equal(bandcampAlbumOf(page), page);
  assert.equal(bandcampAlbumOf(`  ${page}/?from=search#t1 `), page, 'spaces, a last slash, query and fragment aside');
  assert.equal(bandcampAlbumOf('http://Thieverycorporation.Bandcamp.com/album/the-mirror-conspiracy'), page, 'scheme and host case');
  assert.equal(bandcampAlbumOf('thieverycorporation.bandcamp.com/album/the-mirror-conspiracy'), page, 'no scheme');
  assert.equal(bandcampAlbumOf('https://thieverycorporation.bandcamp.com/track/lebanese-blonde'), null, 'a track page');
  assert.equal(bandcampAlbumOf('https://thieverycorporation.bandcamp.com/'), null, 'an artist page');
  assert.equal(bandcampAlbumOf('https://example.com/album/x'), null, 'not Bandcamp');
  assert.equal(bandcampAlbumOf('https://evil.com/?x=a.bandcamp.com/album/y'), null, 'Bandcamp only in its query');
  assert.equal(bandcampAlbumOf('thievery corporation mirror'), null, 'words');
  assert.equal(bandcampAlbumOf(`see ${page}`), null, 'a link among words');
});

test('the search box opens a pasted album link as its Bandcamp view', () => {
  const box = source('lib/ContentControls.svelte');
  assert.match(box, /oninput=\{\(e\) => \(\(typedHere = true\), noteChange\('search'\), follow\(\), e instanceof InputEvent && e\.inputType === 'insertFromPaste' && openPasted\(\)\)\}/,
    'a paste opens it at once (a link typed letter by letter is read on Enter, never half typed)');
  assert.match(box, /else if \(e\.key === 'Enter' && !e\.isComposing\) \{\s*e\.preventDefault\(\);\s*openPasted\(\);/, 'Enter reads it');
  assert.match(box, /const page = bandcampAlbumOf\(pageView\.query\);\s*if \(!page\) return;\s*viewOver\(albumSubject\(BANDCAMP, albumIdOf\(page\)\)\);\s*clear\(\);/,
    'its view over the panel, the words gone');
});
