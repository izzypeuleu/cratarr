// What to do when the stream's source turns out to be gone (localPlayer's appendTrack). On iPhone and iPad the player
// runs on a ManagedMediaSource (localPlayer.svelte.ts:188), which the browser detaches when the audio route changes (a
// car, a headset), on an interruption, and while the page is in the background: from then on every appendBuffer,
// remove, changeType, abort and endOfStream on it throws InvalidStateError, whatever the track is. That is the source
// taken away, not a track that failed, so the stream is opened again where the queue has got to - a few times in a row,
// after which the track is let fail as any other, so a stream that will not come back costs one track and not the rest
// of the queue. Nothing here knows a browser or a player: this is the decision alone, where it can be read and tried
// (web/tests/source-retry.test.ts), as no MediaSource exists in Node to try it against.

/** How many times the stream is opened again for one run of the source being taken away, before the track is let fail. */
export const SOURCE_TRIES = 3;

/** A MediaSource's readyState as the player reads it; null where the player has no stream at all. */
export type SourceReady = 'closed' | 'open' | 'ended' | null;

/** Open the stream again where the queue has got to, or let the track fail as any other. */
export type SourceTry = 'reopen' | 'fail';

/**
 * `tries`: how many times the stream has been opened again already in this run. `at`: the place it would be opened at
 * (s into its track), null where nothing plays and there is nowhere to open it.
 */
export function nextTry({ readyState, tries, at }: { readyState: SourceReady; tries: number; at: number | null }): SourceTry {
  // Only a closed source is one the browser took away. An open one's write failed for a reason of its own, and an ended
  // one is reopened where it is written (the queue's last track was in and more were added since).
  if (readyState !== 'closed') return 'fail';
  if (at === null) return 'fail';
  return tries < SOURCE_TRIES ? 'reopen' : 'fail';
}
