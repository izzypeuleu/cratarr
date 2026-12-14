// DC1b.1's page halves (SCENARIOS-DC1b; P/DC1b-1-REPORT.md "The [Page] halves"): RI3, TK5, LK1 and LC11. Pure parts as tables, the
// rest read from the page's sources.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const SRC = new URL('../src/', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8').replace(/\r\n/g, '\n');
const shared = (f: string) => JSON.parse(readFileSync(new URL(`../../shared/${f}`, import.meta.url), 'utf8'));

const { offeredTo } = await import('../src/lib/menuTable.ts');
const playlistUndo = await import('../src/lib/playlistUndo.ts').catch(() => null);
const lists = await import('../src/lib/lists.ts').catch(() => null);
const playlistEdit = await import('../src/lib/playlistEdit.ts').catch(() => null);

const ALL = { offline: true, playlists: true, share: true, links: true, request: true, manage_requests: true };

/** Each call of `name(` in `text`, its arguments split at the top level. */
function callsOf(text: string, name: string): string[][] {
  const out: string[][] = [];
  for (let at = text.indexOf(`${name}(`); at >= 0; at = text.indexOf(`${name}(`, at + 1)) {
    if (/[\w.]/.test(text[at - 1] ?? '') || /(?:const|function) $/.test(text.slice(at - 9, at))) continue;
    let depth = 1;
    let arg = '';
    const args: string[] = [];
    for (let i = at + name.length + 1; i < text.length; i++) {
      const ch = text[i];
      if ('([{'.includes(ch)) depth++;
      if (')]}'.includes(ch)) depth--;
      if (depth === 0) {
        args.push(arg.trim());
        break;
      }
      if (depth === 1 && ch === ',') {
        args.push(arg.trim());
        arg = '';
      } else arg += ch;
    }
    out.push(args.filter(Boolean));
  }
  return out;
}

test('RI3: no Download or Sync without the right (SCENARIOS-DC1b RI3)', () => {
  const carol = { ...ALL, offline: false };
  const rows: [string, typeof ALL, boolean][] = [
    ['download', ALL, true],
    ['keep', ALL, true],
    ['download', carol, false],
    ['keep', carol, false],
    ['share', carol, true],
    ['addToPlaylist', carol, true],
    ['info', carol, true],
  ];
  for (const [e, p, shown] of rows) assert.equal(offeredTo(e, p), shown, `${e} ${p.offline ? 'with' : 'without'} Download`);
  assert.match(read('lib/MenuTable.svelte'), /offeredTo\(e, me\.permissions\)/, 'every sheet drawn from the table offers them by the right');
});

test('TK5: every add to a playlist offers its undo (SCENARIOS-DC1b TK5)', () => {
  assert.ok(playlistUndo, 'lib/playlistUndo.ts: the words of a playlist write and its replay');
  const { tickWords, replayedTick } = playlistUndo!;
  assert.equal(tickWords('Late', true), 'Added to Late.');
  assert.equal(tickWords('Late', false), 'Taken out of Late.');
  const answer = { playlists: [{ id: 'pl-a2', name: 'Late', member: true }], undo: 'u-7' };
  assert.deepEqual(replayedTick('/api/tracks/cratarr/tr-424/playlists/pl-a2?member=true', answer), { text: 'Added to Late.', undo: 'u-7' }, "the outbox's replay of an offline tick: its token");
  assert.equal(replayedTick('/api/tracks/cratarr/tr-424/playlists/pl-a2?member=true', { ...answer, undo: null }), null, 'no token, no Undo');
  assert.equal(replayedTick('/api/tracks/cratarr/tr-424/favorite?on=true', answer), null, 'not a playlist write');
  const lines = read('lib/tracksToPlaylist.svelte.ts');
  assert.match(lines, /const r = await appendNew\([^;]*;\s*withUndo\(/, "the first add's Undo, as Add again's");
  // PK10 (DC1b.5): the one call is the only path; the one-by-one fallback for servers without it is gone (no backwards compatibility).
  assert.doesNotMatch(lines, /hasBatches|setTrackMember/, 'no one-by-one path');
  assert.match(read('lib/TrackMenu.svelte'), /withUndo\(tickWords\(/, "a track sheet's tick");
  assert.match(read('lib/player/port.svelte.ts'), /withUndo\(tickWords\(/, "the player's tick");
  assert.match(read('lib/later.svelte.ts'), /for \(const f of whenAnswered\) f\(c\.path, answer\)/, "the outbox's replay tells its answer");
  assert.match(read('lib/undo.svelte.ts'), /whenAnswered\.add\(\(path, answer\) => \{\s*const tick = replayedTick\(path, answer\);\s*if \(tick\) withUndo\(/, '…and its toast offers its Undo');
});

test("LK1: the page's lists are shared/lists.json's (SCENARIOS-DC1b LK1)", () => {
  assert.ok(lists, "lib/lists.ts: each kind's list as data");
  const json = shared('lists.json');
  assert.deepEqual(lists!.LISTS, { kinds: json.kinds, places: json.places }, 'the one table, as written by lists.rs');
  const pageView = read('lib/pageView.svelte.ts');
  assert.doesNotMatch(pageView, /label: '(?:Favourites only|Unplayed only|Hide missing tracks|4 stars and up|Mine only|Hide built-in crates|Last played|Rating)'/, 'no switch or order word written in pageView');
  assert.match(pageView, /export const ALBUM_ORDERS[^=]*= ordersOf\('record'\)/);
  assert.match(pageView, /switchesOf\('track'/);
});

test("LC11: a playlist's list follows the switch (SCENARIOS-DC1b LC11)", () => {
  assert.ok(playlistEdit, "lib/playlistEdit.ts: a playlist's edit as its view saves it");
  const { editBody } = playlistEdit!;
  assert.deepEqual(editBody(['a', 'b', 'c'], ['c', 'a'], ['lib-in']), { expected: ['a', 'b', 'c'], entries: ['c', 'a'], without: ['lib-in'] }, 'the switch the rows were drawn with');
  assert.deepEqual(editBody(['a'], [], []), { expected: ['a'], entries: [], without: [] }, 'drawn with none switched off');
  const api = read('lib/api.ts');
  assert.match(api, /export const editPlaylist = \(id: string, expected: string\[\], entries: string\[\], without: readonly string\[\]\)/, 'an edit names its switch');
  assert.match(api, /quietly<PlaylistRowsAnswer>\(`\/api\/playlists\/\$\{encodeURIComponent\(id\)\}\/rows/);
  assert.match(read('lib/generated/PlaylistRowsAnswer.ts'), /export type PlaylistRowsAnswer = \{ source: string, rows: Array<PlaylistRow>, without: Array<string>, \};/, 'the rows say the switch they were drawn with');
  for (const f of ['lib/PlaylistView.svelte', 'lib/RepairTab.svelte']) {
    const calls = callsOf(read(f), 'editPlaylist');
    assert.ok(calls.length > 0, f);
    for (const c of calls) assert.equal(c.length, 4, `${f}: editPlaylist(${c.join(', ')}) sends what its rows said`);
  }
});
