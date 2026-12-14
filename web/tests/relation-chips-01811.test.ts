// The artist's relation chips (the owner, 2026-12-07, for 0.18.11): Members, In and Also as are the artist's relations as the server
// gives them (`properties.relations`), not Discogs' lists; one rule for every row: each a chip that opens (an artist here by its id,
// one not here with a MusicBrainz id through the related artists' open, one only Discogs names by name); bright where the artist has
// records in the library, dim only where it has none; a former member or group struck through. Real name stays Discogs' fact.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const chips = (await import('../src/lib/relationChips.ts')) as typeof import('../src/lib/relationChips.ts');
const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const fact = (value: Record<string, unknown>) => ({ value: { past: false, had: false, ...value }, by: ['musicbrainz'], versions: [] }) as any;

test("Mantaray's members: every chip opens, bright with records, dim without, dim not here, struck through when past", () => {
  const rows = chips.relationRows(
    [
      fact({ kind: 'member', artist: 'ar-12', name: 'Susumu Yokota', had: true }),
      fact({ kind: 'member', artist: 'ar-40', name: 'Here Without Records' }),
      fact({ kind: 'member', source: 'musicbrainz', id: '0f2c-mb', name: 'Not Here' }),
      fact({ kind: 'member', source: 'discogs', id: '777', name: 'Discogs Only', past: true }),
      fact({ kind: 'member_of', artist: 'ar-9', name: 'A Group', had: true, past: true }),
      fact({ kind: 'performance_name', source: 'discogs', id: '5', name: 'Other Name' }),
    ],
    'Real Person',
    'Mantaray',
  );
  // A group with members whose real name is not its members: Full name (0.19.1, tests/real-name).
  assert.deepEqual(rows.map((r) => r.label), ['Full name', 'Members', 'In', 'Also as']);
  assert.deepEqual(rows[0].chips, [{ name: 'Real Person', past: false, bright: true, open: null }], "Full name: Discogs' fact");
  assert.deepEqual(rows[1].chips, [
    { name: 'Susumu Yokota', past: false, bright: true, open: { id: 'ar-12' } },
    { name: 'Here Without Records', past: false, bright: false, open: { id: 'ar-40' } },
    { name: 'Not Here', past: false, bright: false, open: { mbid: '0f2c-mb', name: 'Not Here' } },
    { name: 'Discogs Only', past: true, bright: false, open: { name: 'Discogs Only' } },
  ]);
  assert.deepEqual(rows[2].chips, [{ name: 'A Group', past: true, bright: true, open: { id: 'ar-9' } }], 'struck through, still bright');
  assert.deepEqual(rows[3].chips, [{ name: 'Other Name', past: false, bright: false, open: { name: 'Other Name' } }]);
});

test('Real name only where Discogs gives one other than the name; no relations, no rows', () => {
  assert.deepEqual(chips.relationRows([], 'Mantaray', 'Mantaray'), []);
  assert.deepEqual(chips.relationRows([], null, 'Mantaray'), []);
});

test("ArtistBody: the rows are relationRows of the entity's relations, each relation a button opening it; past struck through, not muted", () => {
  const body = source('ArtistBody.svelte');
  assert.match(body, /relationRows\(relations, discogs\?\.real_name \?\? null, name\)/);
  assert.doesNotMatch(body, /d\.members|d\.groups|d\.aliases/, "Discogs' lists are no row any more");
  assert.match(body, /<button class="chip" class:past=\{x\.past\} class:dim=\{!x\.bright\} onclick=\{\(\) => openChip\(open\)\}/);
  assert.match(body, /const openChip = \(o: ArtistOpen\) => openArtistPage\(o\)\.catch\(/, 'a chip that fails to open says so');
  const css = body.slice(body.indexOf('<style'));
  assert.match(css, /\.facts \.chip\.past \{\s*text-decoration: line-through;\s*\}/);
  assert.match(css, /\.facts \.chip\.dim \{\s*color: var\(--muted\);\s*\}/);
  assert.match(source('PlaylistView.svelte'), /relations=\{artistEntity\.shown\?\.entity\?\.properties\?\.relations \?\? \[\]\}/);
});
