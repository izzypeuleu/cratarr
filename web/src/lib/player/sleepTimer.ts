// The sleep timer's rules, pure. At the app's door: the page holds the server's Sleep (`at_ms`, `end_of_track`) everywhere;
// the app reports its timer and takes one camelCase (`atMs`, `endOfTrack`), so it is read in and handed out here alone. On
// this page's own stream: when its end of the track pauses the music (endOfTrack).
import type { Sleep } from '../generated/Sleep';
export type { Sleep };

/** The app's report of its timer, as a Sleep; none when it is off or unreadable. */
export function sleepFromApp(s: unknown): Sleep | null {
  if (!s || typeof s !== 'object') return null;
  const { atMs, endOfTrack } = s as Record<string, unknown>;
  const timer: Sleep = { at_ms: typeof atMs === 'number' ? atMs : null, end_of_track: endOfTrack === true };
  return timer.at_ms === null && !timer.end_of_track ? null : timer;
}

/** A Sleep as the app takes it (its `sleep` op); none clears it. */
export function sleepToApp(s: Sleep | null): { atMs: number | null; endOfTrack: boolean } {
  return { atMs: s?.at_ms ?? null, endOfTrack: s?.end_of_track ?? false };
}

/** This page's own stream as the end of the track watches it: its track (`index`), how many tracks ended by themselves
 *  (`ends`, lib/localPlayer's count), the seconds the playing one has left (`left`; null while its length is unknown), and
 *  whether a wind moves it (`winding`: a seek's, Next's fast-forward; its place then is the tape's, not the track's pace). */
export type Playing = { index: number; ends: number; left: number | null; winding: boolean };

/** Whether the end of the track pauses now, `was` the stream as last seen: a track ended by itself, or the playing one is in
 *  its last quarter second at its own pace. A move by hand (Next, its fast-forward too, Previous, a queue row, Play now, an
 *  album played) is no end: the timer stays for the end of the track then playing (the owner, 2026-12-16, by question). */
export const endOfTrack = (was: Playing, now: Playing): boolean =>
  now.ends !== was.ends || (!now.winding && now.index === was.index && now.left !== null && now.left < 0.25);
