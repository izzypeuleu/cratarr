// Which list a panel's Filter works on (lib/panelFilterList; 0.19.2, the owner 2026-12-07: "A panel's filter always works on the
// panel, a page's on the page", every panel with a list its own Filter; but a record's panel, 2026-12-10, by question: the
// 2026-10-24 rule stands, an album's filter makes no sense).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { panelFilterList, type PanelShows } from '../src/lib/panelFilterList.ts';

const none: PanelShows = { crate: null, album: false, artist: null, playlist: null, multi: false };

test("a record's panel has no funnel", () => {
  assert.equal(panelFilterList({ ...none, album: true }), null);
});

test("a playlist's and a crate's panels filter their own list; a selection of several has none", () => {
  assert.deepEqual(panelFilterList({ ...none, playlist: { id: 'p-1' }, source: 'cratarr' }), { list: { kind: 'playlist', id: 'p-1' }, source: 'cratarr' });
  assert.deepEqual(panelFilterList({ ...none, crate: { id: 'c-1' } })?.list, { kind: 'crate', id: 'c-1', favourites: undefined, favourite_albums: undefined });
  assert.equal(panelFilterList({ ...none, playlist: { id: 'p-1' }, multi: true }), null);
});
