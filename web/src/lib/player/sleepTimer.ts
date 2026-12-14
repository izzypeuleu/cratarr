// The sleep timer at the app's door: the page holds the server's Sleep (`at_ms`, `end_of_track`) everywhere; the app reports
// its timer and takes one camelCase (`atMs`, `endOfTrack`), so it is read in and handed out here alone. Pure.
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
