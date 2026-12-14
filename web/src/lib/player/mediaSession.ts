// What the system's media controls show (MPRIS, the lock screen, the notification): the playing track's metadata, given
// whenever a track becomes the one playing, by a start or a resume, through one function. A metadata given while nothing
// plays (a restart's queue restored before its own resume) may not reach the controls, so a resume gives it again. Pure.

/** The track the controls last showed, and whether it was playing. */
export type Shown = { index: number; playing: boolean };

/** Whether the controls are due the playing track's metadata: another track, or the same one starting to play. */
export const metadataDue = (was: Shown, now: Shown): boolean => now.index !== was.index || (now.playing && !was.playing);

/** The metadata a track shows: its title, artist, album and cover. */
export function metadataOf(t: { name: string; artist?: string | null; album?: string | null }, cover: string): MediaMetadataInit {
  return { title: t.name, artist: t.artist ?? '', album: t.album ?? '', artwork: [{ src: cover }] };
}
