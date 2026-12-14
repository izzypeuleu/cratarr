// The Filter sheet's axes as last read, per list (lib/axesSeen; 0.18.6, the owner, 2026-12-02: the cards stayed empty until the
// server had counted every axis again).
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { axesKey, axesSeen, sawAxes } = await import('../src/lib/axesSeen.ts');

test('the axes last read for a list are there when its sheet opens again; another list has its own', () => {
  const library = axesKey('library', { list: { kind: 'library' }, source: 'cratarr' }, ['b', 'a']);
  assert.equal(axesSeen(library), undefined, 'nothing read yet');
  sawAxes(library, [{ key: 'type' }]);
  assert.deepEqual(axesSeen(axesKey('library', { list: { kind: 'library' }, source: 'cratarr' }, ['a', 'b'])), [{ key: 'type' }], 'the same list, its libraries in any order');
  assert.equal(axesSeen(axesKey('library', { list: { kind: 'library' }, source: 'cratarr' }, ['a'])), undefined, 'other libraries left out: read anew');
  assert.equal(axesSeen(axesKey('playlists', undefined, undefined)), undefined, 'another list');
});
