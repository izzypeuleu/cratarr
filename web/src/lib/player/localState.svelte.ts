// The local track's playlists and favourite: the server's state covers only its own player's track, so they are
// asked for this one (on each new track, and when the playlists change; lib/player/port).
import { ApiError, trackState, type TrackStateView } from '../api';
import { whenReached } from '../reach.svelte';
import { isServerSource, serverTrackState } from '../serverMode.svelte';
import type { TrackRef } from '../generated/TrackRef';
import { asksServer } from '../subjectSheet';

// `loading`: the playing track's are asked for. Meanwhile the track before's stay shown (the heart, the playlists),
// disabled: the same answer, as between tracks of one album, then shows no change at all.
// `lost`: the last ask got no answer of Cratarr's; it is made again as Cratarr answers anything, spaced (askAgain).
export const localState = $state<{ key: string | null; view: TrackStateView | null; loading: boolean; lost: boolean }>({
  key: null,
  view: null,
  loading: false,
  lost: false,
});
let following: TrackRef | undefined;
const keyOf = (t: TrackRef) => `${t.source}/${t.id}`;
/** Whether what is shown is track `t`'s (an answer come late is another's). */
export const isOf = (t: TrackRef) => localState.key === keyOf(t);

/** A lost ask is made again at the first answer of Cratarr's, then no sooner than a wait that doubles with each loss, up to a
 *  minute. A loss says Cratarr is out of reach (lib/reach), which has the change log and the capabilities read again, and each
 *  answer of theirs says it is reached: asked again at every one, an ask that alone keeps failing went round with them. */
const FIRST_WAIT_MS = 2_000;
const MOST_WAIT_MS = 60_000;
let wait = 0;
/** The ask is not made again before this (ms); `waiting`: the timer that makes it then. */
let notBefore = 0;
let waiting: ReturnType<typeof setTimeout> | undefined;
function askLost() {
  notBefore = Date.now() + wait;
  wait = wait ? Math.min(wait * 2, MOST_WAIT_MS) : FIRST_WAIT_MS;
}
function askAnew() {
  clearTimeout(waiting);
  waiting = undefined;
  wait = notBefore = 0;
}
/** Makes a lost ask again, once its wait is over: with no other answer needed then. Lost once more, the next answer calls this. */
function askAgain() {
  if (!following || !localState.lost || localState.loading) return;
  const left = notBefore - Date.now();
  if (left > 0) {
    waiting ??= setTimeout(() => {
      waiting = undefined;
      askAgain();
    }, left);
    return;
  }
  localState.loading = true;
  loadState(following);
}
whenReached.add(askAgain);

/** Whether a failed ask is an answer all the same: the server's, with its status (lib/api's ApiError). */
const answered = (e: unknown) => e instanceof ApiError && e.status !== undefined;

export async function loadState(t: TrackRef) {
  try {
    // A server's track (decision 0098): its heart is its star there, as its lists said it.
    const view = isServerSource(t.source) ? serverTrackState(t.source, t.id) : await trackState(t.source, t.id);
    if (!isOf(t)) return;
    localState.view = view;
    localState.lost = false;
    askAnew();
  } catch (e) {
    /* shown as in no playlist, without a heart */
    if (isOf(t)) {
      localState.view = null;
      localState.lost = !answered(e);
      if (localState.lost) askLost();
    }
  } finally {
    if (isOf(t)) localState.loading = false;
  }
}

/** What plays is track `t` now: a new one's are asked for. */
export function followTrack(t: TrackRef | undefined) {
  const key = t ? keyOf(t) : null;
  if (key === localState.key) return;
  following = t;
  askAnew();
  localState.key = key;
  localState.lost = false;
  if (!t) localState.view = null;
  localState.loading = !!t;
  if (t) loadState(t);
}

/** The local favourite changed: the answer, if it is still about the playing track. */
export function tookLocal(source: string, id: string, view: TrackStateView) {
  if (isOf({ source, id })) localState.view = view;
}

/** What plays has a favourite, not read yet: on its way, or its ask lost. */
export const favoriteUnread = (): boolean =>
  localState.key !== null && !!following && !localState.view && (localState.loading || localState.lost) && asksServer(following.source, isServerSource);
