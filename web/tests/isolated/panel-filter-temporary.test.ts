// A panel's filter is temporary (0.19.2, the owner 2026-12-07 and 12-10): every open of a panel's list starts with none, and it
// is kept only in the panel's history, Back to that list bringing it back; no filter remembered per kind of panel. A page's
// stays remembered. The real lib/panel and lib/listFilter on tests/harness/pageGlobals, with panel-back.test.ts' history.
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


const { closePlaylist, viewOver, viewPlaylist } = await import('../../src/lib/panel.svelte.ts');
const { filtersOn, setConditions, setSwitch } = await import('../../src/lib/listFilter.svelte.ts');
const { prefs } = await import('../../src/lib/prefs.svelte.ts');
const history = g.history as { back(): void };

const jazz = { axis: 'genre', not: false, value: { kind: 'any_of' as const, values: ['Jazz'] } };

test("a playlist's filter is gone at the next playlist's open, and never remembered for playlists", () => {
  closePlaylist();
  viewPlaylist('playlist:p-1');
  setConditions('playlist', [jazz]);
  assert.equal(filtersOn('playlist'), 1, 'filtered while it shows');
  closePlaylist();
  viewPlaylist('playlist:p-2');
  assert.equal(filtersOn('playlist'), 0, 'another playlist opens with none');
  assert.equal(prefs.filters.playlist, undefined, 'nothing kept for playlists as a kind');
  closePlaylist();
  viewPlaylist('playlist:p-1');
  assert.equal(filtersOn('playlist'), 0, 'the same one opened again: none, an open is a new one');
});

test('back to a playlist over which another list was opened brings its filter back; the list opened over it had none', () => {
  closePlaylist();
  viewPlaylist('playlist:p-1');
  setConditions('playlist', [jazz]);
  setSwitch('playlist', 'favourites', true);
  viewOver('playlist:p-3');
  assert.equal(filtersOn('playlist'), 0, 'the list opened over it starts with none');
  history.back();
  assert.equal(filtersOn('playlist'), 2, 'back: its conditions and switches as they were');
});

test("a page's filter is still remembered", () => {
  closePlaylist();
  setConditions('library', [jazz]);
  assert.equal(prefs.filters.library?.conditions.length, 1);
  setConditions('library', []);
});
