// The announce mixer (lib/announcer), the app's Announcer.kt Mixer one for one, as pure functions over a clip's samples: its
// loudness a block at a time, and the music's gain under it, a block at a time (the envelope the page's audio graph then
// follows): down before the first word, held through the gaps between words, back up after the last.

/** The music under speech: about -14 dB. */
export const DUCK = 0.2;
/** A block of the clip whose loudness (RMS, 0..1) is above this counts as speech. */
export const SPEECH = 0.02;
/** The envelope's steps: how fast the music goes down, how long it stays down after a word, how slowly it returns. */
export const ATTACK_MS = 30;
export const HOLD_MS = 220;
export const RELEASE_MS = 500;
/** How far ahead of the clip the music starts down, so it is down at the first sound. */
export const LOOK_AHEAD_MS = 40;
/** The clip's loudness is measured in blocks this long; the envelope is told a block at a time. */
export const BLOCK_MS = 10;
/** Silence before a clip on a player that plays nothing, so a sleeping speaker wakes first. */
export const WAKE_MS = 400;
/** A clip not out this long after its length is given up. */
export const STUCK_AFTER_MS = 10_000;

/** A clip's loudness a block at a time (RMS of the channels' mean), and the block's length in frames. */
export type Loudness = { loudness: Float32Array; blockFrames: number };

/** The music's gain under a clip, a block at a time (each block's last), from the clip's first frame until it is out and the
 *  music back up; and the mixer's moments, in ms of the clip's time: the music first down at the duck, the end of its last
 *  speech, the music back up; `endMs`, where it is out and up. */
export type Envelope = { gains: Float32Array; ducked: number | null; speechEnd: number | null; released: number | null; endMs: number };

/** A clip's loudness, a block at a time: the RMS of its channels' mean over each block (the app's decode). */
export function loudnessOf(channels: readonly Float32Array[], rate: number): Loudness {
  const blockFrames = Math.max(1, Math.floor((rate * BLOCK_MS) / 1000));
  const frames = channels[0]?.length ?? 0;
  const n = channels.length || 1;
  const loudness = new Float32Array(Math.ceil(frames / blockFrames));
  for (let b = 0; b < loudness.length; b++) {
    const from = b * blockFrames;
    const to = Math.min(frames, from + blockFrames);
    let sum = 0;
    for (let f = from; f < to; f++) {
      let v = 0;
      for (const c of channels) v += c[f];
      v /= n;
      sum += v * v;
    }
    loudness[b] = Math.sqrt(sum / Math.max(1, to - from));
  }
  return { loudness, blockFrames };
}

/** Frames in `ms` at `rate`, as the app counts them. */
const framesIn = (rate: number, ms: number) => Math.floor((rate * ms) / 1000);
/** Ms of the clip's time at frame `f`, as the app tells its marks. */
const msAt = (rate: number, f: number) => Math.floor((f * 1000) / rate);

/** The music's gain under a clip of `frames` (its `loudness` a block of `blockFrames` at a time), as the app's Mixer steps it a
 *  frame at a time: speech just ahead (LOOK_AHEAD_MS) holds the music at the duck until HOLD_MS after it; it goes down by
 *  ATTACK_MS and comes back by RELEASE_MS; past the clip's end it goes on until the music is up (the app's live bug of
 *  2026-10-24: held at the end, the music stayed down). Told a block (BLOCK_MS) at a time, each block's last gain. */
export function duckEnvelope(loudness: ArrayLike<number>, blockFrames: number, frames: number, rate: number): Envelope {
  const attack = 1 / Math.max(1, framesIn(rate, ATTACK_MS));
  const release = 1 / Math.max(1, framesIn(rate, RELEASE_MS));
  const ahead = framesIn(rate, LOOK_AHEAD_MS);
  const hold = framesIn(rate, HOLD_MS);
  const step = Math.max(1, framesIn(rate, BLOCK_MS));
  // Never longer than the clip and a whole hold and release after it.
  const most = frames + ahead + hold + framesIn(rate, RELEASE_MS) + 2 * step;
  const gains: number[] = [];
  let gain = 1;
  let loudUntil = -1;
  let speechEnd = 0;
  let ducked: number | null = null;
  let released: number | null = null;
  let speechEndMark: number | null = null;
  let at = 0;
  for (;;) {
    for (let f = 0; f < step; f++, at++) {
      const near = Math.floor((at + ahead) / blockFrames);
      if (near < loudness.length && loudness[near] > SPEECH) {
        loudUntil = at + ahead + hold;
        speechEnd = Math.min(frames, (near + 1) * blockFrames);
      }
      const target = at <= loudUntil ? DUCK : 1;
      gain = gain > target ? Math.max(target, gain - attack) : Math.min(target, gain + release);
      if (ducked === null && gain <= DUCK + 0.001) ducked = at;
      if (ducked !== null && released === null && at > loudUntil && gain >= 0.999) {
        released = at;
        speechEndMark = speechEnd;
      }
    }
    gains.push(gain);
    if ((at >= frames && gain >= 0.999) || at >= most) break;
  }
  return {
    gains: Float32Array.from(gains),
    ducked: ducked === null ? null : msAt(rate, ducked),
    speechEnd: speechEndMark === null ? null : msAt(rate, speechEndMark),
    released: released === null ? null : msAt(rate, released),
    endMs: msAt(rate, at),
  };
}

/** The music rising from `from` at the release's pace, a block at a time, to full (a clip given up: never at once). */
export function riseCurve(from: number, rate: number): Float32Array {
  const release = 1 / Math.max(1, framesIn(rate, RELEASE_MS));
  const step = Math.max(1, framesIn(rate, BLOCK_MS));
  const out: number[] = [];
  let gain = Math.min(1, Math.max(0, from));
  do {
    gain = Math.min(1, gain + release * step);
    out.push(gain);
  } while (gain < 1);
  return Float32Array.from(out);
}
