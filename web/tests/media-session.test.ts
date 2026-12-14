// What the system's media controls show (lib/player/mediaSession): the playing track's metadata, given whenever a track becomes
// the one playing, by a start or a resume (a restart's own resume among them), through one function; a resume shows exactly
// what a start does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { metadataDue, metadataOf } = await import('../src/lib/player/mediaSession.ts');

test('another track is due its metadata, playing or not', () => {
  assert.equal(metadataDue({ index: 2, playing: true }, { index: 3, playing: true }), true);
  assert.equal(metadataDue({ index: -1, playing: false }, { index: 3, playing: false }), true, 'a queue restored');
});

test('the same track starting to play is due it again: a resume with no track start', () => {
  assert.equal(metadataDue({ index: 3, playing: false }, { index: 3, playing: true }), true);
});

test('nothing else is due it', () => {
  assert.equal(metadataDue({ index: 3, playing: true }, { index: 3, playing: true }), false, 'still playing');
  assert.equal(metadataDue({ index: 3, playing: true }, { index: 3, playing: false }), false, 'paused');
  assert.equal(metadataDue({ index: 3, playing: false }, { index: 3, playing: false }), false, 'still paused');
});

test("a track's metadata: its title, artist, album and cover", () => {
  const cover = 'http://cratarr.local/api/cover/cratarr/al-2654';
  assert.deepEqual(metadataOf({ name: 'III. Andante – Più adagio', artist: 'Emil Gilels', album: 'Piano Concertos' }, cover), {
    title: 'III. Andante – Più adagio',
    artist: 'Emil Gilels',
    album: 'Piano Concertos',
    artwork: [{ src: cover }],
  });
  assert.deepEqual(metadataOf({ name: 'Untitled', artist: null, album: undefined }, cover), { title: 'Untitled', artist: '', album: '', artwork: [{ src: cover }] });
});

test('the player gives it in one place, by that rule', () => {
  const player = readFileSync(new URL('../src/lib/localPlayer.svelte.ts', import.meta.url), 'utf8');
  assert.equal((player.match(/mediaSession\.metadata = (?!null)/g) ?? []).length, 1, 'one place');
  // Taken off in one place too: a stop (tests/stop-lets-go.test.ts).
  assert.equal((player.match(/mediaSession\.metadata = null/g) ?? []).length, 1, 'taken off once, by a stop');
  assert.match(player, /navigator\.mediaSession\.metadata = new MediaMetadata\(metadataOf\(t, src\)\);/);
  assert.match(player, /if \(metadataDue\(shown, now\)\) showOnLockScreen\(\);/, 'due on a start and on a resume alike');
});
