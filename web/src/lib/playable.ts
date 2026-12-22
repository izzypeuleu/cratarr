// Which rows of a list a play puts in the queue. The page's Play of an album (lib/output.svelte.ts's playAlbumHere) takes
// them as its view gives them: each row's track goes in the queue as the server hands it over.
import type { PlaylistRow } from './generated/PlaylistRow';

/** The rows of `rows` that play: every one, in its place. */
export function playable(rows: readonly PlaylistRow[]): PlaylistRow[] {
  return [...rows];
}
