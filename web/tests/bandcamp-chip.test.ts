// BCA.5 and BCA.9 (the owner, 2026-12-11, by question): a Bandcamp album's artist chip opens who the server found the credit is,
// by their MusicBrainz id; a shared name offers its candidates; none found, being asked or failed, unable, its title saying why.
// The card that opened the view hands on its artists by id: each chip opens at once. Never a name alone opening anyone.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { bandcampChips } = await import('../src/lib/artistIds.ts');
const QUAY = '00000000-0000-4000-8000-000000000611';
const OTHER = '00000000-0000-4000-8000-000000000612';
const candidate = (mbid: string) => ({ mbid, name: 'Quay', disambiguation: null, kind: null, country: null, years: null });

test('found: the chip opens them by their MusicBrainz id', () => {
  assert.deepEqual(bandcampChips({ state: 'found', mbid: QUAY, name: 'Quay', how: 'bandcamp_link' }, 'Quay'), [
    { label: 'Quay', open: { mbid: QUAY, name: 'Quay' }, candidates: null, why: null },
  ]);
});

test('a shared name: the chip offers its candidates', () => {
  const c = [candidate(QUAY), candidate(OTHER)];
  assert.deepEqual(bandcampChips({ state: 'candidates', name: 'Quay', candidates: c }, 'Quay'), [{ label: 'Quay', open: null, candidates: c, why: null }]);
});

test('none found, being asked or failed: unable, saying why; nothing known, unable', () => {
  const why = (state: 'none' | 'asking' | 'failed') => bandcampChips({ state }, 'Quay')[0];
  assert.deepEqual(why('none'), { label: 'Quay', open: null, candidates: null, why: 'Not on MusicBrainz' });
  assert.deepEqual(why('asking'), { label: 'Quay', open: null, candidates: null, why: 'Looking it up…' });
  assert.deepEqual(why('failed'), { label: 'Quay', open: null, candidates: null, why: 'MusicBrainz could not be asked' });
  assert.deepEqual(bandcampChips(undefined, 'Quay'), [{ label: 'Quay', open: null, candidates: null, why: null }]);
});

test("the card's artists, handed on by id, open at once, whatever the lookup says", () => {
  const given = [
    { label: 'Alpha', open: { id: 'ar-142' } },
    { label: 'Guest', open: { mbid: OTHER, name: 'Guest' } },
  ];
  assert.deepEqual(bandcampChips({ state: 'asking' }, 'Alpha & Guest', given), [
    { label: 'Alpha', open: { id: 'ar-142' }, candidates: null, why: null },
    { label: 'Guest', open: { mbid: OTHER, name: 'Guest' }, candidates: null, why: null },
  ]);
  assert.deepEqual(bandcampChips(undefined, 'Alpha', [{ label: 'Alpha', open: { name: 'Alpha' } }]), [{ label: 'Alpha', open: null, candidates: null, why: null }], 'never a name alone');
});
