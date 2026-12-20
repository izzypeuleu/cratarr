// What choosing where to play asks first (lib/playOnChoice): joining a player that plays already is asked (take it over or
// not); anything else moves the music at once.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { asked } = await import('../src/lib/playOnChoice.ts');

const playing = { online: true, playing: true };
const paused = { online: true, playing: false };
const away = { online: false, playing: true };

test('a player that plays already, chosen while music plays here, is asked about first', () => {
  assert.equal(asked('player:Salon', 'local', playing, true), 'join');
  assert.equal(asked('player:Salon', 'player:Kitchen', playing, true), 'join', 'from another player driven');
});

test('a player paused, away, or chosen with no music here, takes the music at once', () => {
  assert.equal(asked('player:Salon', 'local', paused, true), 'move');
  assert.equal(asked('player:Salon', 'local', away, true), 'move');
  assert.equal(asked('player:Salon', 'local', playing, false), 'move', 'nothing here to take along');
});

test('the place already chosen asks nothing', () => {
  assert.equal(asked('player:Salon', 'player:Salon', playing, true), 'move');
  assert.equal(asked('local', 'local', undefined, true), 'move');
});

// Parting (the owner, 2026-12-17): this device chosen while it drives a player that plays asks whether to move the music
// here or to decouple it, the player playing on. Red first: it moves the music at once.
test('this device, chosen while driving a player that plays, asks: move the music, or decouple it', () => {
  assert.equal(asked('local', 'player:Laptop', undefined, true, playing), 'part');
  assert.equal(asked('local', 'player:Laptop', undefined, false, playing), 'part', 'whatever this device holds');
});

test('this device, chosen while driving a player paused or away, takes the music back at once', () => {
  assert.equal(asked('local', 'player:Laptop', undefined, true, paused), 'move');
  assert.equal(asked('local', 'player:Laptop', undefined, true, away), 'move');
});
