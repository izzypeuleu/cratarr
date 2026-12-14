// T1 rank 1 (TYPED-CONTRACT-T1 D1): a page's report (PUT /api/players/{name}/state) tells each queue entry as Cratarr
// holds it, the generated QueueTrack: its name, artist, album and album id always, as the server always sends them,
// whether or not the server describes tracks itself (lib/described puts the server's description over them).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { LocalTrack } from '../src/lib/localPlayer.svelte';

const queue: LocalTrack[] = [
  { entry: 'e1', source: 'cratarr', id: 'tr-1', name: 'So What', artist: 'Miles Davis', album: 'Kind of Blue', album_id: 'al-1' },
  { entry: 'e2', source: 'bandcamp', id: 'bc-9', name: 'Untitled', artist: null, album: null, album_id: null, lane: 'next', from: 'lib-2' },
];

test('the report built for a queue carries every entry with what QueueTrack requires', async () => {
  const { reportEntry } = await import('../src/lib/reportQueue.ts');
  // Called as the red's and the green's alike: whether the server describes is asked of both, the green needs it not.
  const entry = reportEntry as unknown as (q: LocalTrack, described?: boolean) => Record<string, unknown>;
  for (const described of [true, false]) {
    const sent = queue.map((q) => entry(q, described));
    assert.deepEqual(sent.map((e) => e.name), ['So What', 'Untitled'], `names, described ${described}`);
    for (const [i, e] of sent.entries()) {
      for (const k of ['artist', 'album', 'album_id'] as const) {
        assert.ok(k in e, `${k} on entry ${i}, described ${described}`);
        assert.equal(e[k], queue[i][k]);
      }
    }
  }
});

test('its entry, lane and copy go as before', async () => {
  const { reportEntry } = await import('../src/lib/reportQueue.ts');
  const entry = reportEntry as unknown as (q: LocalTrack, described?: boolean) => Record<string, unknown>;
  const [a, b] = queue.map((q) => entry(q, true));
  assert.deepEqual([a.entry, a.source, a.id, 'lane' in a, 'from' in a], ['e1', 'cratarr', 'tr-1', false, false]);
  assert.deepEqual([b.entry, b.lane, b.from], ['e2', 'next', 'lib-2']);
});
