// LVA.3's label row (SCENARIOS-DC3 LVA.3, MATCH.8 (e); TP12): a label joined into another, told by the live channel (`changed {
// store: "catalogue", rev, ids: [{ id: la-306, op: "merged", into: la-301 }] }`, app/events.rs `labels_told`), re-keys every level of
// the panel's history and its address to the one it went into, as an artist's join does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

const g = globalThis as Record<string, unknown>;
const entries: { state: unknown; url: string }[] = [{ state: null, url: 'http://cratarr.test/#/library' }];
let at = 0;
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
  },
};

test("LVA.3's label row: the stream's label join re-keys the panel, its history and its address", async () => {
  const panelMod = (await import('../../src/lib/panel.svelte.ts')) as Record<string, any>;
  const { panel, viewPlaylist, viewOver, backOne } = panelMod;
  const { emit } = await import('../../src/lib/events.svelte.ts');
  viewPlaylist('label:la-306');
  viewOver('label:la-313');
  viewOver('label:la-306');
  assert.equal(typeof panelMod.labelJoined, 'function', 'panel.labelJoined: every level of the history re-keyed');
  await import('../../src/lib/cache.svelte.ts');
  emit('changed', { store: 'catalogue', rev: 160, ids: [{ id: 'la-306', op: 'merged', into: 'la-301' }] });
  assert.equal(panel.viewed, 'label:la-301', 'the open level');
  assert.ok(location.href.includes(encodeURIComponent('label:la-301')), `the address: ${location.href}`);
  assert.ok(!location.href.includes('la-306'));
  backOne();
  assert.equal(panel.viewed, 'label:la-313');
  backOne();
  assert.equal(panel.viewed, 'label:la-301', 'the history');
});
