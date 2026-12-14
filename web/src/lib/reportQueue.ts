// One entry of the queue a page's report tells Cratarr (PUT /api/players/{name}/state, lib/playOnTarget): which track,
// its entry, its lane and its copy. Apart from playOnTarget's runes, so the page's tests reach it.
import type { QueueTrack } from './generated/QueueTrack';
import type { LocalTrack } from './localPlayer.svelte';

/** As Cratarr holds it (the generated QueueTrack, TYPED-CONTRACT-T1 rank 1): its name, artist, album and album id always,
 *  as the server always sends them. Where the server describes tracks (lib/described), its description goes over them. */
export function reportEntry(q: LocalTrack): QueueTrack {
  return {
    entry: q.entry,
    source: q.source,
    id: q.id,
    name: q.name,
    artist: q.artist,
    album: q.album,
    album_id: q.album_id,
    ...(q.lane ? { lane: q.lane } : {}),
    ...(q.from ? { from: q.from } : {}),
  };
}
