// Global search is not coupled to the page it is opened from (0.19.1, the owner, 2026-12-08, from 0.19.0's staging: Susumu
// Yokota searched on Library, its global search showed no Records and one artist). Every kind and its whole answer, wherever it
// opens: no kind left out for the page's (decision 0072's `except` goes), no scope chip, no "shown above" count; the page's own
// search stays the page's filter. As NN/g's scoped search: results never narrowed by where one came from.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

globalThis.fetch = (async () => new Response('{}', { headers: { 'content-type': 'application/json' } })) as typeof fetch;

const { pageView } = await import('../../src/lib/pageView.svelte.ts');
const search = await import('../../src/lib/globalSearch.svelte.ts');
const { globalGroups, globalSearch } = search;

const found = {
  groups: {
    album: { items: [{ kind: 'album', subject: 'album:cratarr/al-1', title: 'Plantation', sub: 'Susumu Yokota', score: 1, matched: [] }], total: 7 },
    artist: { items: [{ kind: 'artist', subject: 'artist:cratarr/ar-1', title: 'Susumu Yokota', sub: '', score: 1, matched: [] }], total: 3 },
    crate: { items: [{ kind: 'crate', subject: 'crate:c-1', title: 'Yokota', sub: '', score: 1, matched: [] }], total: 1 },
  },
};

test('every kind, whatever page it opens from: the records too on Library, the crates on Crates', () => {
  pageView.query = 'Susumu Yokota';
  globalSearch.found = { q: 'Susumu Yokota', r: found as never };
  const kinds = globalGroups().map((g) => g.kind);
  for (const k of ['album', 'artist', 'crate']) assert.ok(kinds.includes(k), `${k} shown: ${kinds.join(', ')}`);
});

test('each kind with its whole count, nothing taken off for what the page shows', () => {
  pageView.query = 'Susumu Yokota';
  globalSearch.found = { q: 'Susumu Yokota', r: found as never };
  const album = globalGroups().find((g) => g.kind === 'album');
  assert.equal(album?.total, 7);
});

test('no page kinds to leave out any more', () => {
  assert.equal('pageKinds' in search, false, 'lib/globalSearch says no kinds of a page');
});
