// A track's "Disc 2 of 3" (0.19.1, the owner, 2026-12-08): counted from the record's places, as the record's disc headings and
// the album's `discs` are (one rule per shown fact), never from the file's own disc tags.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

globalThis.fetch = (async () => new Response('{}', { headers: { 'content-type': 'application/json' } })) as typeof fetch;
const { factsOf } = await import('../../src/lib/trackFacts.svelte.ts');

const tags = (...t: [string, string][]) => t.map(([name, value]) => ({ name, value }));
const file = (more: object) =>
  ({ path: 'a.flac', folder: null, format: 'flac', bitrate_kbps: null, sample_rate_hz: null, bit_depth: null, channels: null, duration_ms: null, bpm: null, size: null, modified: null, added: null, genres: [], play_count: null, last_played: null, ...more }) as never;

test("the record's place: disc 2 of 3, whatever the file's tag says", () => {
  const f = factsOf(file({ tags: tags(['tracknumber', '3/10'], ['discnumber', '1/2']), disc: 2, discs: 3 }), null);
  assert.equal(f.track?.full, 'Track 3 of 10 · Disc 2 of 3');
});

test('a record of one disc: no disc, even with a disc tag of two', () => {
  const f = factsOf(file({ tags: tags(['tracknumber', '3'], ['discnumber', '1/2']), disc: 1, discs: 1 }), null);
  assert.equal(f.track?.full, 'Track 3');
});

test('no place known (another server): no disc from the tags', () => {
  const f = factsOf(file({ tags: tags(['tracknumber', '3'], ['discnumber', '2/3']) }), null);
  assert.equal(f.track?.full, 'Track 3');
});
