// Every source the server asks has its row, its page and its switch in Settings › Connections (EQ1; the owner, 2026-12-04: "All
// sources should be treated equally"). The server lists them (`GET /api/settings/sources`): each one's label, whether it is on
// (null: no switch, Spotify's, a person's own connection alone) and its pace now. The page shows each as a row in Discovery and
// metadata opening its own page; a page shows its switch, its state and its pace. Pure parts in lib/sources.ts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const sources = await import('../src/lib/sources.ts').catch(() => null);

test("a source's pace as Settings says it", () => {
  assert.ok(sources, 'lib/sources.ts');
  const { paceLine } = sources!;
  const s = (apart_ms: number | null, at_once: number | null) => ({ name: 'x', label: 'X', on: true, apart_ms, at_once });
  assert.equal(paceLine(s(1100, 1)), 'One question every 1.1 s');
  assert.equal(paceLine(s(2000, 1)), 'One question every 2 s');
  assert.equal(paceLine(s(350, 3)), 'One question every 0.35 s · 3 at a time');
  assert.equal(paceLine(s(0, 1)), 'One at a time');
  assert.equal(paceLine(s(0, 4)), '4 at a time');
  assert.equal(paceLine(s(null, null)), null, 'no turn: nothing said');
});

test('the sources with no page of their own share one', () => {
  const { plainSources, PAGED } = sources!;
  const list = ['musicbrainz', 'discogs', 'acoustid', 'bandcamp', 'lastfm', 'listenbrainz', 'wikimedia', 'coverartarchive', 'theaudiodb', 'spotify'].map(
    (name) => ({ name, label: name, on: name === 'spotify' ? null : true, apart_ms: 0, at_once: 1 }),
  );
  assert.deepEqual([...PAGED], ['musicbrainz', 'discogs', 'acoustid', 'bandcamp', 'lastfm']);
  assert.deepEqual(
    plainSources(list).map((s) => s.name),
    ['listenbrainz', 'wikimedia', 'coverartarchive', 'theaudiodb', 'spotify'],
  );
  assert.deepEqual(plainSources(null), []);
});

test('Connections: every source a row, a page, its switch and its pace', () => {
  const api = read('lib/api.ts');
  assert.match(api, /export const getSources = /, 'the list read');
  assert.match(api, /export const setSourceOn = /, 'the one way to switch a source');
  assert.match(api, /'\/api\/settings\/sources'/);
  const part = read('lib/settings/ConnectionsPart.svelte');
  assert.match(part, /plainSources\(srcs\)/, "the five's rows and pages");
  assert.match(part, /setSourceOn\(/, 'switched through the one route');
  for (const page of ['MUSICBRAINZ', 'DISCOGS', 'LASTFM', 'ACOUSTID', 'BANDCAMP']) {
    const at = part.indexOf(`{:else if thing === ${page}}`);
    assert.ok(at >= 0, page);
    const next = part.indexOf('{:else', at + 10);
    assert.match(part.slice(at, next), /name="Pace" value=\{paceOf\(/, `${page}'s page shows its pace`);
  }
  assert.match(part.slice(part.indexOf('{:else if thing === ACOUSTID}')), /name="Use AcoustID"/, 'AcoustID switched as the others');
});
