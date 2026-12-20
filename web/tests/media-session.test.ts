// What the system's media controls show (lib/player/mediaSession): the playing track's metadata, given whenever a track becomes
// the one playing, by a start or a resume (a restart's own resume among them), through one function; a resume shows exactly
// what a start does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { metadataDue, metadataOf, positionDue } = await import('../src/lib/player/mediaSession.ts');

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

// The position the controls are given: Chromium tells the system's controls a seek (MPRIS "Seeked") at each position given, so
// the clock's four ticks a second were four seeks a second, paused or playing, each redrawing the desktop's sound applet. Given
// only when it says something new: another track, a start or a pause, another length, or a place away from where the controls
// reckon it (its last place, moved on by the time since while it plays) by more than a second.
const was = { index: 3, playing: true, duration: 200, position: 10, at: 1000 };

test('the first position is due', () => {
  assert.equal(positionDue(null, was), true);
});

test('a tick that says nothing new is not due, playing or paused', () => {
  assert.equal(positionDue(was, { ...was, position: 10.25, at: 1250 }), false, 'a quarter second on, playing');
  assert.equal(positionDue(was, { ...was, position: 40.3, at: 31_000 }), false, 'half a minute on, playing');
  const paused = { ...was, playing: false };
  assert.equal(positionDue(paused, { ...paused, at: 61_000 }), false, 'a minute on, paused where it was');
});

test('another track, a start or a pause, another length, or a jump is due', () => {
  assert.equal(positionDue(was, { ...was, index: 4, duration: 180, position: 0, at: 1250 }), true, 'the next track');
  assert.equal(positionDue(was, { ...was, playing: false, position: 10.25, at: 1250 }), true, 'paused');
  assert.equal(positionDue({ ...was, playing: false }, { ...was, at: 5000 }), true, 'resumed');
  assert.equal(positionDue(was, { ...was, duration: 201, position: 10.25, at: 1250 }), true, 'its length known better');
  assert.equal(positionDue(was, { ...was, position: 90, at: 1250 }), true, 'a seek ahead');
  assert.equal(positionDue(was, { ...was, position: 2, at: 1250 }), true, 'a seek back');
  assert.equal(positionDue(was, { ...was, position: 10.25, at: 3500 }), true, 'held up two seconds');
});

test('the player gives the position in one place, only when it is due', () => {
  const player = readFileSync(new URL('../src/lib/localPlayer.svelte.ts', import.meta.url), 'utf8');
  assert.equal((player.match(/setPositionState\(/g) ?? []).length, 1, 'one place');
  assert.match(player, /if \(positionDue\(placed, here\)\) \{\s*try \{\s*navigator\.mediaSession\.setPositionState\(/, 'only when due');
  assert.match(player, /placed = here;/, 'what was given kept');
});
