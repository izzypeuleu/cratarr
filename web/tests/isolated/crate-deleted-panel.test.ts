// A crate deleted, in the panel (0.18.12), and a playlist by the same rule (the repository audit of 2026-12-10, item 8): the
// real lib/panel on tests/harness/pageGlobals, with panel-back.test.ts' history.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

const g = globalThis as Record<string, unknown>;
type Entry = { state: unknown; url: string };
const entries: Entry[] = [{ state: null, url: 'http://cratarr.test/#/home' }];
let at = 0;
const heard: Record<string, (() => void)[]> = {};
const fire = (type: string) => (heard[type] ?? []).forEach((f) => f());
const go = (url?: string) => {
  const href = url ? new URL(url, entries[at].url).href : entries[at].url;
  g.location = new URL(href);
  return href;
};
go();
g.history = {
  get state() {
    return entries[at].state;
  },
  replaceState(state: unknown, _title: string, url?: string) {
    entries[at] = { state: structuredClone(state), url: go(url) };
  },
  pushState(state: unknown, _title: string, url?: string) {
    entries.splice(at + 1);
    entries.push({ state: structuredClone(state), url: go(url) });
    at += 1;
  },
  back() {
    at -= 1;
    go();
    fire('popstate');
  },
};
g.addEventListener = (type: string, f: () => void) => void (heard[type] ??= []).push(f);

const { closePlaylist, crateDeleted, panel, playlistDeleted, viewOver, viewPlaylist, viewSelection } = await import('../../src/lib/panel.svelte.ts');
const history = g.history as { back(): void };

// 0.18.12 (the owner's crate item, part 3): a crate deleted closes every view of it, as a playlist deleted does: its view and its
// edit mode, wherever they are in the panel's trail, the panel back on what is left, or closed. Today the panel stayed on "That
// crate is gone."
test("a crate deleted closes every view of it in the panel's trail, the rest kept", () => {
  closePlaylist();
  viewPlaylist('playlist:p-1');
  viewOver('crate:c-3');
  viewOver('album:cratarr/al-2');
  viewOver('crate:c-3');
  viewOver('crate-edit:c-3');
  crateDeleted('c-3');
  assert.equal(panel.viewed, 'album:cratarr/al-2', 'its views gone, the album opened from it kept');
  history.back();
  assert.equal(panel.viewed, 'playlist:p-1', 'and the level under it, the crate taken out between');
});

test('a crate deleted where only its views were open closes the panel', () => {
  closePlaylist();
  viewPlaylist('crate:c-4');
  viewOver('crate-edit:c-4');
  crateDeleted('c-4');
  assert.equal(panel.viewed, null);
});

test("another crate's views stay", () => {
  closePlaylist();
  viewPlaylist('crate:c-5');
  crateDeleted('c-6');
  assert.equal(panel.viewed, 'crate:c-5');
});

// 0.19.2 (the owner's crate test, 2026-12-09): a new crate saved from the builder shows over it (PlaylistView's saveCrate, a step),
// its draft forgotten. Deleted then, the panel landed back on that builder, empty: the builder it was saved from goes with it.
test('a crate deleted after its save from the builder never lands back on the empty builder', () => {
  closePlaylist();
  viewPlaylist('playlist:p-1');
  viewOver('crate-new');
  viewPlaylist('crate:c-7');
  crateDeleted('c-7');
  assert.equal(panel.viewed, 'playlist:p-1', 'the builder it was saved from gone with it, the level under it kept');
});

test('a crate saved from a builder opened alone, then deleted, closes the panel', () => {
  closePlaylist();
  viewPlaylist('crate-new');
  viewPlaylist('crate:c-8');
  crateDeleted('c-8');
  assert.equal(panel.viewed, null);
});

// The repository audit of 2026-12-10 (item 8): a playlist deleted leaves every level of the panel's trail, by the crate's
// rule, one rule for one fact. Only the level shown let it go, so Back from an album opened from it reopened it, gone.
test("a playlist deleted closes every view of it in the panel's trail, the rest kept", () => {
  closePlaylist();
  viewPlaylist('pl-1');
  viewOver('pl-2');
  viewOver('album:cratarr/al-2');
  playlistDeleted('pl-2');
  assert.equal(panel.viewed, 'album:cratarr/al-2', 'the album opened from it kept');
  history.back();
  assert.equal(panel.viewed, 'pl-1', 'and the level under it, the playlist taken out between');
});

test('a playlist deleted out of several viewed together leaves the others, at any level', () => {
  closePlaylist();
  viewSelection(['pl-3', 'pl-4'], 'tracks', 'step');
  viewOver('album:cratarr/al-3');
  playlistDeleted('pl-3');
  assert.equal(panel.viewed, 'album:cratarr/al-3');
  history.back();
  assert.deepEqual(panel.selection, ['pl-4'], 'the others kept, without it');
});

test('a playlist deleted where it shows goes back to the level under it, and closes the panel at the last', () => {
  closePlaylist();
  viewPlaylist('pl-5');
  viewOver('pl-6');
  playlistDeleted('pl-6');
  assert.equal(panel.viewed, 'pl-5');
  playlistDeleted('pl-5');
  assert.equal(panel.viewed, null);
});

test("another playlist's views stay", () => {
  closePlaylist();
  viewPlaylist('pl-7');
  playlistDeleted('pl-8');
  assert.equal(panel.viewed, 'pl-7');
});
