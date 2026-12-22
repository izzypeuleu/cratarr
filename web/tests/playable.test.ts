// Which rows a play may put in the queue (lib/playable): a row the library holds a track for, whose file is here. Red
// first: the page's Play of an album queues every row, `id: null` and all, and each of those asks for
// `/api/stream/cratarr/null`, refused, once per track.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { playable } = await import('../src/lib/playable.ts');
type PlaylistRow = import('../src/lib/generated/PlaylistRow.ts').PlaylistRow;

/** A row as an album's view serves it: the fields a play reads, plus the two this module goes by (`id`, `missing`). */
const row = (name: string, id: string | null, missing = false): PlaylistRow => ({
  entry: `Some artist/An album/${name}.flac`,
  file: `${name}.flac`,
  id,
  name,
  artist: 'Some artist',
  album: 'An album',
  duration_secs: 181,
  missing,
});

test('a row with a track id and its file here plays, in its place', () => {
  const one = row('One', 'tk-1');
  const two = row('Two', 'tk-2');
  assert.deepEqual(playable([one, two]), [one, two]);
});

test('a row the library has no track for is left out', () => {
  const one = row('One', 'tk-1');
  const arriving = row('Two', null);
  assert.deepEqual(playable([one, arriving]), [one]);
});

test('a row whose file is gone is left out', () => {
  const one = row('One', 'tk-1');
  const gone = row('Two', 'tk-2', true);
  assert.deepEqual(playable([one, gone]), [one]);
});

test('nothing that can play is nothing', () => {
  assert.deepEqual(playable([row('One', null), row('Two', null)]), []);
});
