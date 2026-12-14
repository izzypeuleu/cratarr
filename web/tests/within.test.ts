// UPG.7 (SCENARIOS-DC3.md UPG.7, "Autoplay within an artist"): after the step, the server's state names Autoplay's within an artist
// by the artist's id as well as its name (`ar-202`, the artist credited on what the queue plays); "the device takes the id from the
// server's state". lib/within reads a player's or an app's `within` (decision 0094). Red first: it dropped the id (UPG-REPORT).
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { collectionIn } = await import('../src/lib/within.ts');

test("UPG.7: an artist's within keeps the artist's id from the server's state", () => {
  assert.deepEqual(collectionIn({ kind: 'artist', source: 'cratarr', name: 'Jimi Hendrix', id: 'ar-202' }), {
    kind: 'artist',
    source: 'cratarr',
    name: 'Jimi Hendrix',
    id: 'ar-202',
  });
  assert.deepEqual(collectionIn({ kind: 'artist', source: 'cratarr', name: 'Jimi Hendrix', id: 'ar-202', without: ['cratarr/1', 3] }), {
    kind: 'artist',
    source: 'cratarr',
    name: 'Jimi Hendrix',
    id: 'ar-202',
    without: ['cratarr/1'],
  });
  assert.deepEqual(collectionIn({ kind: 'artist', source: 'jf', name: 'Air', id: null }), { kind: 'artist', source: 'jf', name: 'Air' }, 'none: by its name');
  assert.deepEqual(collectionIn({ kind: 'artist', source: 'jf', name: 'Air', id: '' }), { kind: 'artist', source: 'jf', name: 'Air' });
  assert.equal(collectionIn({ kind: 'artist', source: 'cratarr', id: 'ar-202' }), null, 'a name, as before');
});
