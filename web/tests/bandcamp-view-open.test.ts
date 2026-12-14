// BCA.6 and BCA.9 (the owner, 2026-12-11, by question): a Bandcamp album's view sends its open beside its GET, which begins its
// artist's lookup on the server, with the artists the card that opened it handed on by id; it reads again when Cratarr says that
// page's lookup changed; its chips are bandcampChips'. A Bandcamp-only card's tap hands on its artists.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { handOn, handedOn, givenOf } = await import('../src/lib/handedOn.ts');
const source = (file: string) => readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const MBID = '00000000-0000-4000-8000-000000000612';

test("a card's artists are handed on to the view it opens, and sent by id alone", () => {
  const artists = [
    { label: 'Alpha', open: { id: 'ar-142' } },
    { label: 'Guest', open: { mbid: MBID, name: 'Guest' } },
    { label: 'Someone', open: { name: 'Someone' } },
  ];
  handOn('album:bandcamp/x', artists);
  assert.deepEqual(handedOn('album:bandcamp/x'), artists);
  assert.equal(handedOn('album:bandcamp/y'), null, 'another view: nothing');
  assert.deepEqual(givenOf(artists), [{ id: 'ar-142' }, { mbid: MBID }], 'never a name');
  assert.deepEqual(givenOf(null), []);
  handOn('album:bandcamp/x', []);
  assert.equal(handedOn('album:bandcamp/x'), null, 'none handed on: nothing kept');
});

test("the view's open, its re-read and its chips", () => {
  const api = source('lib/api.ts');
  assert.match(api, /export const openAlbumView = \(source: string, album: string, artists: \(\{ id: string \} \| \{ mbid: string \}\)\[\]\) =>\s*post<OpenAlbumAnswer>\(`\/api\/albums\/\$\{encodeURIComponent\(source\)\}\/\$\{encodeURIComponent\(album\)\}\/open`, \{ artists \}\)/);
  const view = source('lib/PlaylistView.svelte');
  assert.match(view, /openAlbumView\(a\.source, a\.id, givenOf\(handedOn\(albumSubject\(a\.source, a\.id\)\)\)\)/, 'its open, with what was handed on');
  assert.match(view, /area === 'bandcamp' && album\?\.source === BANDCAMP && \(!page \|\| samePage\(page, previewPage\(album\.id\) \?\? ''\)\) && bandcampChanged\+\+/, 'read again when its page changed');
  assert.match(view, /void bandcampChanged;/, 'its read follows it');
  assert.match(view, /bandcampChips\(albumHead\.bandcamp_credit, albumHead\.artist \?\? '', handedOn\(albumSubject\(album\.source, album\.id\)\)\)/, 'its chips');
  const discover = source('Discover.svelte');
  assert.match(discover, /'bandcamp' in how\) handOn\(albumSubject\(BANDCAMP, albumIdOf\(how\.bandcamp\)\), cardArtists\(a\)\)/, 'a Bandcamp-only card hands on its artists');
});
