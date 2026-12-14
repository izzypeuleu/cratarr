// A record's view with no record (0.19.2; seen on production 2026-12-10 00:32: `album:cratarr/undefined`, whose three reads the
// server refused, and no page line to say who opened it): the real lib/panel on tests/harness/pageGlobals, with
// crate-deleted-panel.test.ts' history, and the server's page log stood in for.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

const g = globalThis as Record<string, unknown>;
type Entry = { state: unknown; url: string };
const entries: Entry[] = [{ state: null, url: 'http://cratarr.test/#/home' }];
let at = 0;
const heard: Record<string, (() => void)[]> = {};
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
    (heard.popstate ?? []).forEach((f) => f());
  },
};
g.addEventListener = (type: string, f: () => void) => void (heard[type] ??= []).push(f);

type Sent = { words: string; where: string; at: number };
const sent: Sent[] = [];
g.fetch = async (path: string, init?: { method?: string; body?: string }) => {
  if (`${init?.method ?? 'GET'} ${path}` === 'POST /api/log/page') sent.push(JSON.parse(init!.body!));
  return new Response(null, { status: 204 });
};
const settle = async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
};

const { albumOf, closePlaylist, panel, viewOver, viewPlaylist } = await import('../../src/lib/panel.svelte.ts');

test('a record named with no id is no record: none, "undefined" or "null"', () => {
  assert.deepEqual(albumOf('album:cratarr/al-2'), { source: 'cratarr', id: 'al-2' });
  for (const id of ['undefined', 'null', '']) assert.equal(albumOf(`album:cratarr/${id}`), null, `"${id}"`);
});

/** The opener of the views below, named in the line its refused open sends. */
function openFromNowhere(how: (name: string) => void) {
  how('album:cratarr/undefined');
}

test("a record's view with no id is never opened, over a list or alone, and its opener is logged", async () => {
  closePlaylist();
  viewPlaylist('playlist:p-1');
  sent.length = 0;
  openFromNowhere(viewOver);
  assert.equal(panel.viewed, 'playlist:p-1', 'over a list: the list stays');
  closePlaylist();
  openFromNowhere(viewPlaylist);
  assert.equal(panel.viewed, null, 'alone: nothing opens');
  await settle();
  assert.equal(sent.length, 2, `one page line per refused open: ${JSON.stringify(sent)}`);
  for (const s of sent) {
    assert.match(s.words, /album:cratarr\/undefined/, 'the view refused');
    assert.match(s.words, /openFromNowhere/, 'and its opener, from the stack');
  }
});
