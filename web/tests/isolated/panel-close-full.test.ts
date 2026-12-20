// #8 (0.19.5, 2026-12-14, a phone): a panel drawn full, a level deeper, had no Close: Back went one level at a time and Home
// replaced the page under it. The owner's ruling, by question: the full panel's bar holds Back, Home and Close; Close closes the
// panel, every level of it, and leaves the page under it as it was; Back and Home stay as they are, and the panel beside the page
// keeps its Close. Its bars read from PlaylistView (a whole app to draw it); what Close does, on the real lib/panel on
// tests/harness/pageGlobals with a history that keeps its entries, as tests/isolated/panel-back's. Red first at e7b034bca.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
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

const { closePlaylist, panel, panelDepth, setBeside, viewOver, viewPlaylist } = await import('../../src/lib/panel.svelte.ts');
const { pageHere } = await import('../../src/lib/addresses.ts');
const history = g.history as { back(): void };

/** A link followed to another page. */
function visit(hash: string) {
  entries.splice(at + 1);
  entries.push({ state: null, url: new URL(hash, entries[at].url).href });
  at += 1;
  go();
  fire('hashchange');
}

const view = readFileSync(new URL('../../src/lib/PlaylistView.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
/** A bar's buttons as drawn, by their titles, and what each does. */
const buttons = (part: string) => [...part.matchAll(/<button [^>]*title="([^"]+)" onclick=\{([^}]*\}?)\}/g)].map((m) => [m[1], m[2]]);
const leave = view.slice(view.indexOf('{#snippet leave()}'), view.indexOf('{/snippet}', view.indexOf('{#snippet leave()}')));
const [fullBar, besideBar] = leave.split('{:else}');
const sub = view.slice(view.indexOf('<div class="bar sub">'), view.indexOf('<div class="subtitle">', view.indexOf('<div class="bar sub">')));

test("#8: the full panel's bar holds Back, Home and Close; Close closes the panel, as the panel beside the page's does", () => {
  assert.ok(fullBar.includes('{#if full}'), 'the full branch read');
  assert.deepEqual(
    buttons(fullBar).map(([t]) => t),
    ['Back', 'Home', 'Close'],
    'Back and Home as they are, then Close',
  );
  assert.deepEqual(buttons(fullBar)[2], ['Close', '() => closePlaylist()'], 'Close closes the panel, whatever its level');
  assert.deepEqual(buttons(fullBar)[0], ['Back', '() => (canGoBack ? backOne() : closePlaylist())'], 'Back as it is');
  assert.deepEqual(buttons(besideBar).map(([t]) => t), ['Back', 'Close'], 'beside the page: as it is');
});

test("#8: a full panel's other views (Info, Export...) have Close beside Back and Home too", () => {
  const titles = [...sub.matchAll(/title="([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(titles, ['Back', 'Home', 'Close']);
  assert.match(sub, /\{#if full\}[^]*title="Close" onclick=\{\(\) => closePlaylist\(\)\}[^]*\{\/if\}/, 'Close only where the panel is full');
});

test('#8: Close on a full panel a level deeper closes every level and leaves the page under it as it was', () => {
  setBeside(false);
  closePlaylist();
  visit('#/library');
  viewPlaylist('album:cratarr/al-1');
  viewOver('artist:cratarr/ar-2');
  assert.equal(panelDepth(), 2, 'a level deeper');
  closePlaylist();
  assert.equal(panel.viewed, null, 'the panel closed');
  assert.equal(panelDepth(), 0, 'every level of it');
  assert.equal(pageHere(), 'library', 'the page under it as it was');
  assert.equal(new URL(String(g.location)).hash, '#/library', 'its address with no view');
  history.back();
  assert.equal(pageHere(), 'home', 'Back then moves the page, never the panel closed');
  assert.equal(panel.viewed, null);
});
