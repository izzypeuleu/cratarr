// Where a sequence-mode MP3 goes in its stream (lib/player/mp3Offset), from the player's own places: a seek inside the
// track of a fresh stream, a whole file sent from its first frame for a seek, Cratarr's own MP3 form, a track appended
// later in the stream (whole, and mid-flight), and the same seek on a stream that is not managed.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { mp3Offset } = await import('../src/lib/player/mp3Offset.ts');

test('a seek inside the track of a fresh stream, managed: the audio starts at 0 and the frame or two before it plays untrimmed', () => {
  // 138.134 s into the track (start -138.134), its first frame 138.096 s in, the encoder's silence before that: below 0,
  // where a managed stream holds nothing.
  assert.equal(mp3Offset(-0.038, -138.134, 138.096, true), 0);
});

test('a whole file sent from its first frame for a seek, managed: the offset stays as it was, below 0', () => {
  // The stream could not start at the place asked, so `made` is 0 and the offset is the seek itself: the audio starts at
  // the track's top whatever this says, and placing it at 0 would only put the clock `from` ahead of it.
  assert.equal(mp3Offset(-138.146, -138.134, 0, true), -138.134);
});

test("Cratarr's own MP3 form, made from the place asked (x-pre-skip): its offset is already 0 there", () => {
  assert.equal(mp3Offset(-0.013, -138.134, 138.134, true), 0);
  assert.equal(mp3Offset(-0.013, -138.134, 138.134, false), 0);
});

test('a track appended later in the stream, whole, managed: its place past the stream start is kept', () => {
  assert.equal(mp3Offset(189.99, 190, 0, true), 189.99);
});

test('a track appended later in the stream, its audio beginning there (a retry mid-flight), managed: its place is kept', () => {
  assert.equal(mp3Offset(190.488, 190, 0.5, true), 190.488);
});

test('the same seek on a stream that is not managed keeps its offset below 0', () => {
  assert.ok(Math.abs(mp3Offset(-0.038, -138.134, 138.096, false) + 0.038) < 1e-9);
});

test('a fresh stream from 0 keeps 0 on either: only the encoder delay is let go', () => {
  assert.equal(mp3Offset(-0.012, 0, 0, true), 0);
  assert.equal(mp3Offset(-0.012, 0, 0, false), 0);
});
