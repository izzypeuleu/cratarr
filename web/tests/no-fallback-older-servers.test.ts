// PK10 (T-DC1b-22, no backwards compatibility): the playlist and track sheets keep no second path for a server before 0.9.4. The
// batch calls are the only path: no capability probe (`hasBatches`' of `/api/library/tracks`), no `missingCall` fallback in the
// playlist sheet, no one-by-one branch behind the probe in the several sheet. LK9 after it: the Library's tracks list it probed goes.
// Red first: api.ts:3257 (`hasBatches`), PM:185 and :302 (`missingCall`), tracksToPlaylist.svelte.ts:122, api.ts:3224 (`libraryTracks`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const SRC = new URL('../src/', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8').replace(/\r\n/g, '\n');

test('no fallback for older servers', () => {
  const api = read('lib/api.ts');
  assert.ok(!/export const hasBatches\b/.test(api), 'api.ts still probes for batches (hasBatches)');
  assert.ok(!api.includes('Left out by a server from before several users'), "api.ts's Playlist still says a server may leave its facts out");
  assert.ok(!read('lib/PlaylistMenu.svelte').includes('missingCall'), 'the playlist sheet still falls back on missingCall');
  const several = read('lib/tracksToPlaylist.svelte.ts');
  assert.ok(!several.includes('hasBatches'), 'the several sheet still asks hasBatches');
  assert.ok(!several.includes('setTrackMember'), 'the several sheet still adds one by one behind the probe');
  assert.ok(!read('lib/capabilities.svelte.ts').includes('tellBatches'), 'the capabilities still tell the probe');
});

test('no dead list path: the Library tracks list it probed goes', () => {
  const api = read('lib/api.ts');
  assert.ok(!/export const libraryTracks\b/.test(api), 'api.ts still asks /api/library/tracks (libraryTracks)');
  assert.ok(!api.includes('`/api/library/tracks?'), 'api.ts still names the route');
});
