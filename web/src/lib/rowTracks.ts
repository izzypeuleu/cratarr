// A view's rows as the tracks they play (lib/PlaylistView), pure. Each through the view's source, or its own where the server
// names one: a record not had's row its Bandcamp page has (0.19.9, the owner: "the tracklist cannot be used to queue the
// Bandcamp tracks"), which plays as the preview's Play does, never added to a playlist. Only the rows that play go in
// (lib/playable): one the library has no track for, or whose file is gone, is left out, so no queue asks for a null id.
import { BANDCAMP } from './bandcampPreview';
import type { LocalTrack } from './localPlayer.svelte';
import type { PlaylistRow } from './generated/PlaylistRow';
import { playable } from './playable';

/** `list`'s rows as tracks; `src` the view's source, `albumId` its album's id where it is an album (its cover, and the
 *  Incoming page's mark on what plays). A row of another source carries its own album id, if any: not the record's. */
export const rowTracks = (list: readonly PlaylistRow[], src: string, albumId: string | null): LocalTrack[] =>
  playable(list).map((x) => {
    const source = x.source ?? src;
    return {
      source,
      id: x.id!,
      name: x.name ?? x.file,
      artist: x.artist,
      album: x.album,
      album_id: (x.source ? x.album_id : (albumId ?? x.album_id)) ?? null,
      album_type: x.album_type ?? null,
      album_secondary: x.album_secondary ?? [],
      duration_secs: x.duration_secs,
      ...(source === BANDCAMP ? { addable: false } : {}),
    };
  });
