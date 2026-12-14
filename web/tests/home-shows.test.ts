// What Home shows out of reach (lib/homeShows; one offline mode): its line says Home or the rest of it, from each section's answer.
// The case e2e/offline-lines found: a section answered empty (the device's answer, no rows) and the rest failed showed nothing,
// yet Home said "The rest of Home", as only failures counted as nothing.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { homeShows } = await import('../src/lib/homeShows.ts');

test('a section answered with no rows shows nothing, as a failed one: with none showing rows, none', () => {
  assert.equal(homeShows(['empty', 'failed', 'failed']), 'none', "the offline table's case");
  assert.equal(homeShows(['empty', 'empty']), 'none');
  assert.equal(homeShows(['failed']), 'none');
  assert.equal(homeShows([]), 'none', 'no sections: nothing shown');
});

test('any section with rows: some', () => {
  assert.equal(homeShows(['failed', 'rows', 'empty']), 'some');
  assert.equal(homeShows(['rows']), 'some');
});

test('one still to come shows nothing yet', () => {
  assert.equal(homeShows(['waiting', 'failed']), 'none');
  assert.equal(homeShows(['waiting', 'rows']), 'some');
});
