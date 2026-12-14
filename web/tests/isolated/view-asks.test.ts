// SCENARIOS-0181's page half: a shown playlist's views ask Cratarr only for what changed, one ask of each in flight. On 0.17 a slow
// Cratarr, its reach flapping and every pushed state restarted the rows, the profile and the suggestions of one playlist, none
// cancelled: 184 asks in flight at 14:08 on 2026-11-27. The views' effects run here as Svelte runs them (tests/harness/runes); the
// views' own source is checked to set them up as the fixture does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';
import { flushSync, runes } from '../harness/runes.ts';

type Playlist = { id: string; name: string; member: boolean; count: number; dead: number; links: []; spoken: [] };
type Views = { live: { playlists: Playlist[] }; asks: { rows: number; profile: number; suggestions: number }; show: (id: string) => () => void };
type Asks = typeof import('../../src/lib/viewAsks.svelte.ts');

const views = await runes<Views>(new URL('../harness/views-fixture.svelte.ts', import.meta.url));
const { OneAsk, wasAborted, keepSaid } = await runes<Asks>(new URL('../../src/lib/viewAsks.svelte.ts', import.meta.url));
const api = (await import('../../src/lib/api.ts')) as Record<string, any>;
const { reach } = (await import('../../src/lib/reach.svelte.ts')) as { reach: { away: boolean } };
const src = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

const att = (count: number, dead = 0): Playlist => ({ id: 'pl-3f3eca818efb', name: 'ATT', member: false, count, dead, links: [], spoken: [] });
const other: Playlist = { id: 'pl-other', name: 'Other', member: false, count: 4, dead: 0, links: [], spoken: [] };

/** The body of `name`'s first `$effect` after `from` in a component's source. */
const after = (text: string, from: string, length = 1400) => text.slice(text.indexOf(from), text.indexOf(from) + length);

/** 0181.6 (red first): SuggestedTracks' new ask aborts the one before; an aborted ask shows nothing and logs nothing. */
test('suggested_tracks_cancel_their_earlier_ask', () => {
  const ask = new OneAsk();
  const first = ask.next();
  const second = ask.next();
  assert.deepEqual([first.aborted, second.aborted], [true, false], 'the earlier ask aborted, the new one not');
  ask.stop();
  assert.ok(second.aborted, 'the panel gone: its ask too');
  assert.ok(wasAborted(new DOMException('gone', 'AbortError')), 'an aborted ask is told apart');
  assert.ok(!wasAborted(new Error('Cratarr does not answer')), 'a failure is not');
  const panel = src('lib/SuggestedTracks.svelte');
  assert.match(panel, /new OneAsk\(\)/);
  assert.match(panel, /crateRows\([^;]*asks\.next\(\)\)/, 'its ask carries the signal');
  assert.match(panel, /if \(wasAborted\(e\)\) return;/, 'an aborted ask shows nothing');
});

/** 0181.8 (red first): a pushed state bringing the same playlist (the same id, count and dead) restarts no view's ask; a real
 *  change restarts those that read it. */
test('a_pushed_state_with_the_same_playlist_asks_nothing', () => {
  views.live.playlists = [att(100), other];
  const stop = views.show('pl-3f3eca818efb');
  flushSync();
  const shown = { ...views.asks };
  assert.deepEqual(shown, { rows: 1, profile: 1, suggestions: 1 }, 'each view asked once as it showed');
  for (let n = 0; n < 5; n++) {
    views.live.playlists = [att(100), { ...other }];
    flushSync();
  }
  assert.deepEqual(views.asks, shown, 'five pushed states, the same playlist: no ask');
  views.live.playlists = [att(101), other];
  flushSync();
  assert.deepEqual(views.asks, { rows: 2, profile: 1, suggestions: 2 }, 'a track added: its rows and its suggestions, not its profile');
  stop();
  const page = src('lib/PlaylistView.svelte');
  assert.match(page, /const shownList = shownValues\(\(\) => p\);/);
  const rows = after(page, '// The rows: asked for when the playlist is viewed');
  assert.match(rows, /void shownList\.count;\n\s+void shownList\.dead;/, 'the rows follow its values');
  assert.doesNotMatch(rows, /void p\?\.count|void p\?\.dead/, 'not its object');
  assert.match(page, /return shownList\.id \? \{ list: \{ kind: 'playlist', id: shownList\.id \}/, "the profile's list from its id");
  assert.match(page, /<SuggestedTracks id=\{p\.id\} name=\{p\.name\} count=\{shownList\.count\} \/>/);
});

/** 0181.9 (red first): reads moving to the device and back ask nothing for the shown playlist: what the device cannot say (the
 *  whole count, the dead) stays as Cratarr last said it. */
test('reads_switching_to_the_device_and_back_ask_nothing', () => {
  const said = [att(111, 2), other];
  const device = [att(37, 0), { ...other, count: 1 }, { ...other, id: 'pl-new', count: 3 }];
  assert.deepEqual(
    keepSaid(device, said).map((p) => [p.id, p.count, p.dead]),
    [
      ['pl-3f3eca818efb', 111, 2],
      ['pl-other', 4, 0],
      ['pl-new', 3, 0],
    ],
    "Cratarr's count and dead kept; one it never said is the device's",
  );
  views.live.playlists = said;
  const stop = views.show('pl-3f3eca818efb');
  flushSync();
  const shown = { ...views.asks };
  for (let n = 0; n < 4; n++) {
    views.live.playlists = keepSaid(device, said);
    flushSync();
    views.live.playlists = [att(111, 2), { ...other }];
    flushSync();
  }
  assert.deepEqual(views.asks, shown, 'four switches each way: no ask');
  stop();
  const live = src('lib/live.svelte.ts');
  const reads = after(live, 'export async function refresh()', 900);
  assert.match(reads, /keepSaid\(playlists, /, "the device's playlists keep what Cratarr said");
});

/** 0181.10 (red first): a view's new ask aborts its old one before it is made, through lib/api: the aborted fetch is no failure (no
 *  word, no "out of reach"), and the rows, the profile and the suggestions each ask so. */
test('a_views_new_ask_cancels_its_old_one', async () => {
  const signals: AbortSignal[] = [];
  const g = globalThis as Record<string, unknown>;
  g.fetch = (_path: string, init?: RequestInit) =>
    new Promise((_resolve, reject) => {
      const s = init!.signal!;
      signals.push(s);
      s.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
    });
  const ask = new OneAsk();
  const settled = (p: Promise<unknown>) => Promise.race([p.then(() => 'answered', (e) => e), new Promise((r) => setTimeout(() => r('still in flight'), 300))]);
  const first = api.crateRows('like:list:pl-3f3eca818efb', 0, 10, undefined, undefined, undefined, {}, null, ask.next());
  const second = api.crateRows('like:list:pl-3f3eca818efb', 0, 10, undefined, undefined, undefined, {}, null, ask.next());
  const was = await settled(first);
  assert.ok(wasAborted(was), `the first ask aborted, not ${String(was)}`);
  assert.equal(reach.away, false, 'an aborted ask is no sign Cratarr is out of reach');
  const profile = new OneAsk();
  const p1 = api.filterList({ kind: 'playlist', id: 'pl-3f3eca818efb' }, [], undefined, undefined, undefined, false, profile.next());
  const p2 = api.filterList({ kind: 'playlist', id: 'pl-3f3eca818efb' }, [], undefined, undefined, undefined, false, profile.next());
  assert.ok(wasAborted(await settled(p1)), "the profile's earlier ask aborted");
  const rows = new OneAsk();
  const r1 = api.playlistRows('pl-3f3eca818efb', undefined, rows.next());
  const r2 = api.playlistRows('pl-3f3eca818efb', undefined, rows.next());
  assert.ok(wasAborted(await settled(r1)), "the rows' earlier ask aborted");
  ask.stop();
  profile.stop();
  rows.stop();
  for (const last of [second, p2, r2]) assert.ok(wasAborted(await settled(last)), 'the view gone: its last ask aborted too');
  assert.equal(reach.away, false, 'and still no sign Cratarr is out of reach');
  const page = src('lib/PlaylistView.svelte');
  assert.match(after(page, '// The rows: asked for when the playlist is viewed', 5000), /rowsAsk\.next\(\)/, 'the rows ask through their one ask');
  assert.match(after(page, 'let profileOf = ', 2500), /filterList\([^;]*profileAsk\.next\(\)\)/, 'the profile too');
});
