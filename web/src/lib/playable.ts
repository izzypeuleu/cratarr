// Which rows of a list a play puts in the queue (lib/output.svelte.ts's playAlbumHere). A row the library has no track
// for has no id to stream: queued, each one asked GET /api/stream/cratarr/null, which the server refused with "That track
// is not in the library." once per track, so nothing in that queue played and its every queue report was refused as
// well (422, `queue[0].id: invalid type: null`). A row whose file is gone (`missing`) has nothing to read either. So:
// an id, and a file in the Music folder.
import type { PlaylistRow } from './generated/PlaylistRow';

/** The rows of `rows` that play: those the library matched to a track, and whose file is here. */
export function playable(rows: readonly PlaylistRow[]): PlaylistRow[] {
  return rows.filter((r) => !!r.id && !r.missing);
}
