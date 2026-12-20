// What the system's media controls show (MPRIS, the lock screen, the notification): the playing track's metadata, given
// whenever a track becomes the one playing, by a start or a resume, through one function. A metadata given while nothing
// plays (a restart's queue restored before its own resume) may not reach the controls, so a resume gives it again. The
// position is given only when it says something new (`positionDue`). Pure.

/** The track the controls last showed, and whether it was playing. */
export type Shown = { index: number; playing: boolean };

/** Whether the controls are due the playing track's metadata: another track, or the same one starting to play. */
export const metadataDue = (was: Shown, now: Shown): boolean => now.index !== was.index || (now.playing && !was.playing);

/** The metadata a track shows: its title, artist, album and cover. */
export function metadataOf(t: { name: string; artist?: string | null; album?: string | null }, cover: string): MediaMetadataInit {
  return { title: t.name, artist: t.artist ?? '', album: t.album ?? '', artwork: [{ src: cover }] };
}

/** The position the controls were last given: the track, whether it played, its length and place (seconds), and when (ms). */
export type Placed = Shown & { duration: number; position: number; at: number };

/** How far, in seconds, the place may stray from where the controls reckon it before they are given it again. */
const STRAY = 1;

/**
 * Whether the controls are due the position again. Chromium tells the controls a seek (MPRIS "Seeked") at each position given,
 * so never at each tick: only another track, a start or a pause, another length, or a place away from where the controls reckon
 * it (its last place, moved on by the time since while it plays) by more than `STRAY`.
 */
export function positionDue(was: Placed | null, now: Placed): boolean {
  if (!was || now.index !== was.index || now.playing !== was.playing || now.duration !== was.duration) return true;
  const reckoned = was.position + (was.playing ? (now.at - was.at) / 1000 : 0);
  return Math.abs(now.position - reckoned) > STRAY;
}
