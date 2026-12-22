// Where music plays (decisions 0022, 0031): in this browser or app (local, lib/localPlayer.svelte.ts), or on one of
// Cratarr's own players (Play On, lib/playOn.svelte.ts), which the page drives as it drives the local player. The media
// server's player (remote, decision 0019) went from Cratarr's mode in 0.12; a Jellyfin mode lists that server's own
// players by name (0.13). A browser that cannot play here with no player chosen has nowhere to play (lib/player/port). The player shows each the same way: the queue the page holds is
// presented as a now-playing view like the server's. Switching moves the music: the queue and the position go to the
// other side, which plays from there, and the side that played stops.
import { playedHere, playingHere } from './scrobbles.svelte';
import { scrobblesOnce } from './wasm/scrobbleRule';
import { away, pickHere } from './away.svelte';
import { DEVICE, deviceAlbumView } from './deviceMusic.svelte';
import { isServerSource, serverAlbumView } from './serverMode.svelte';
import { albumView, playerCommand, playlistTrackIds, queueTracks, trackDetails, reportPlays, type HeardEvent, type PlayMode, type Playlist } from './api';
import { untrack } from 'svelte';
import { canPlayHere, cutForNow, keptHere, local, playQueue, type LocalTrack } from './localPlayer.svelte';
import { inApp } from './app.svelte';
import { rewindNow } from './ramping.svelte';
import { drivenName, follow, outputNow, playOn, pointAt, selfName } from './playOn.svelte';
import { handoverEnds } from './handoverEnds';
import { port } from './player/port.svelte';
import { prefs } from './prefs.svelte';
import { toast } from './toast.svelte';
import { keep, readKept } from './keptStore';
import { accountKey, pageGoing, whenAccount, whenLeaving } from './account';
import { heldHere } from './deviceAnswers.svelte';
import { playsToTell } from './playsToTell';
import { reach, whenReached } from './reach.svelte';
import { Said } from './said';
import { playable } from './playable';

// Which player the page drives, and what this device's queue shows of what plays: the port's (lib/player/port).
export { isLocal, localNowPlaying, localState, tookLocal } from './player/port.svelte';

/** Whether the music plays in this page (its stream, or the app it runs in). */
export const playsHere = () => outputNow() === 'local' && canPlayHere;

// Leaving the page stops what plays in this browser, so a reload or closing the tab asks first (the browser's own
// "Leave site?"), but only while this browser is playing, and not once the account's own doing has it going.
addEventListener('beforeunload', (e) => {
  if (pageGoing() || !playsHere() || local.index < 0 || local.paused) return;
  e.preventDefault();
  e.returnValue = '';
});


/** The playlists as shown with what plays: membership of the server's player's track, or of the local one. */
export const shownPlaylists = (): Playlist[] => port().playlists();
/** Whether `shownPlaylists` has been read: until then its [] is not known to be empty, and a count says nothing
 *  rather than "0 tracks" (the owner, 2026-10-24). */
export const playlistsKnown = () => port().playlistsKnown();

/** Puts what plays in the playlist or takes it out, where the output is. */
export const setPlayingMember = (playlistId: string, member: boolean) => port().setMember(playlistId, member);

// A track the engine could not play is skipped (as a player does); it says which and why, once. The line goes once a
// later track plays (the engine clears the error), unless another toast replaced it meanwhile.
let errorToast: number | null = null;
$effect.root(() => {
  $effect(() => {
    const e = local.error;
    untrack(() => {
      if (e) {
        toast.show({ text: e, tone: 'error' });
        errorToast = toast.current?.id ?? null;
      } else if (errorToast !== null) {
        if (toast.current?.id === errorToast) toast.dismiss();
        errorToast = null;
      }
    });
  });
});

// Every track heard is told (decision 0064). A play counts (decision 0022) once a track has played 90% through
// (Jellyfin's own "played" mark), once per time it is reached in the queue: told then, as finished. A track left
// before that is told when it is left: skipped for another track, stopped when the queue ends; one heard for less than
// a second is not. The server keeps it for the account it plays as.
const PLAYED_AT = 0.9;
const keyOf = (t: LocalTrack) => `${t.source}/${t.id}`;
/** The queue place being heard (index and track), from when, how far it got, and whether it was told as counted. */
type Hearing = { at: string; track: LocalTrack; started: number; heard: number; length: number | null; counted: boolean };
let hearing: Hearing | null = null;
/** A report and whose it is: those not yet taken wait on this device (lib/playsToTell). */
type Unsent = HeardEvent & { account?: string };
const PLAYS = 'plays';
const plays = playsToTell<Unsent>(
  (told) => reportPlays(told.map(({ account: _, ...e }) => e)),
  accountKey,
  (list) => void keep(PLAYS, list),
);
heldHere.plays = () => plays.waiting().filter((p) => p.account === accountKey());
if (typeof window !== 'undefined') {
  readKept<Unsent[]>(PLAYS).then((v) => {
    if (!Array.isArray(v) || !v.length) return;
    plays.took(v);
    if (!reach.away) plays.tell();
  });
  whenReached.add(plays.tell);
  whenAccount.add(plays.tell);
  whenLeaving.add(plays.tell);
}
/** A report's own id; `crypto.randomUUID` needs a secure page (a LAN address is plain http). */
const reportId = () => (typeof crypto !== 'undefined' && 'randomUUID' in crypto ? crypto.randomUUID() : `${Date.now()}-${Math.random().toString(36).slice(2)}`);
/** A play of this browser's as it is scrobbled from here (decision 0091), its id its report's. */
const asScrobble = (h: Hearing, id: string) => ({
  id,
  at: Math.floor(h.started / 1000),
  artist: h.track.artist ?? '',
  title: h.track.name,
  album: h.track.album ?? null,
  duration_secs: h.length,
});
function tell(h: Hearing, ended: HeardEvent['ended'], counts: boolean) {
  const account = accountKey();
  const id = reportId();
  // From each device (decision 0091): the play counted is scrobbled from here too, by the same id, past the services' floor
  // (0.19.9: a play a tap cut short counts here, but scrobbles only as Last.fm and ListenBrainz would have it).
  if (counts && h.track.artist) void scrobblesOnce(h.heard, h.length).then((ok) => ok && playedHere(asScrobble(h, id)));
  plays.add({
    id,
    source: h.track.source,
    track: h.track.id,
    at: h.started,
    ended,
    counts,
    heard_secs: Math.round(h.heard),
    length_secs: h.length === null ? undefined : Math.round(h.length),
    player: prefs.browserName || undefined,
    context: keptHere.id ? `queue:${keptHere.id}` : undefined,
    ...(account === null ? {} : { account }),
  });
}
$effect.root(() => {
  $effect(() => {
    const t = local.queue[local.index];
    const at = `${local.index}/${t ? keyOf(t) : ''}`;
    // Told where it plays: here; a player of Cratarr's tells its own, and so does the app this page may run in
    // (decision 0033: offline and behind a locked screen too).
    if (!playsHere() || inApp) {
      hearing = null;
      return;
    }
    // Winding is no listening (decision 0074), forward or back, nor are the tracks a wind passes through the queue: the
    // hearing waits until it plays on, where it landed.
    if (rewindNow.on) return;
    if (hearing && hearing.at !== at) {
      // Cut short by a Play now: played for the time it got, not skipped (the owner, 2026-11-02).
      const cut = cutForNow.at === `${hearing.at.split('/')[0]}/${keyOf(hearing.track)}`;
      if (cut) cutForNow.at = null;
      if (!hearing.counted && hearing.heard >= 1) tell(hearing, cut ? 'stopped' : t ? 'skipped' : 'stopped', cut);
      hearing = null;
    }
    if (!t) return;
    if (!hearing) {
      hearing = { at, track: t, started: Date.now(), heard: 0, length: null, counted: false };
      if (t.artist) playingHere(asScrobble(hearing, ''));
    }
    hearing.heard = Math.max(hearing.heard, local.position);
    hearing.length = local.duration ?? hearing.length;
    const d = local.duration;
    if (hearing.counted || !d || local.position < d * PLAYED_AT) return;
    hearing.counted = true;
    tell(hearing, 'finished', true);
  });
});

// Track details (title, artist, album) arrive lazily: a playlist starts with ids only; the playing track and the next
// few are filled in as the queue moves.
const asked = new Set<string>();
async function fill(from: number) {
  for (let i = Math.max(0, from); i < Math.min(local.queue.length, from + 4); i++) {
    const t = local.queue[i];
    const key = `${t.source}/${t.id}`;
    if (t.name || asked.has(key)) continue;
    asked.add(key);
    try {
      const d = await trackDetails(t.source, t.id);
      const j = local.queue.findIndex((q) => q.source === t.source && q.id === t.id && !q.name);
      if (j >= 0) local.queue[j] = { ...local.queue[j], name: d.name, artist: d.artist, album: d.album, album_id: local.queue[j].album_id ?? d.album_id };
    } catch {
      asked.delete(key);
    }
  }
}
$effect.root(() => {
  $effect(() => {
    void local.index;
    void local.queue.length;
    fill(local.index);
  });
});

/** Plays a playlist where the page plays (its tracks fetched, then the details); false with no player to play on. */
export async function playPlaylistHere(id: string, mode: PlayMode): Promise<boolean> {
  const p = port();
  if (!p.holdsQueue) return false;
  await p.playPlaylist(id, mode);
  return true;
}

/** Plays a playlist where the output is (its menu's Play, Shuffle, Play next and Add to queue; its view's buttons):
 *  here, or on the server's player, showing the new track once it is there for Play and Shuffle. */
export const startPlaylist = async (id: string, mode: PlayMode) => port().playPlaylist(id, mode);

/** Several playlists (the selection's ⋮, decision 0025): their tracks one playlist after another, in the order given,
 *  each once, here or on the server's player. */
export async function startPlaylists(ids: string[], mode: PlayMode) {
  // What plays is the server's choice (500 at most, a shuffle drawn from all of them; lib/play): one playlist by its
  // id, several as their tracks, each once, in their order (the owner, 2026-10-23: a playlist's and a multi-select's
  // Play and Shuffle too).
  const { playCollection } = await import('./play.svelte');
  // The queue is named by the playlists' names, never their ids (decision 0101: an id is its own, `pl-` and digits).
  const nameOf = (id: string) => shownPlaylists().find((p) => p.id === id)?.name ?? id;
  if (ids.length === 1) return playCollection({ kind: 'playlist', id: ids[0] }, mode, nameOf(ids[0]));
  let source = '';
  const seen = new Set<string>();
  const all: string[] = [];
  for (const id of ids) {
    const r = await playlistTrackIds(id, prefs.source || undefined);
    source = r.source;
    for (const t of r.ids) if (!seen.has(t)) seen.add(t) && all.push(t);
  }
  if (!all.length) throw new Said('None of their tracks can be found.');
  await playCollection({ kind: 'tracks', source, ids: all }, mode, ids.map(nameOf).join(', '));
}

/** Plays a playlist from one of its tracks (a tap on a row of its view, decision 0023): these tracks from `index`, here
 *  or on the server's player. */
export const playPlaylistFrom = async (name: string, source: string, tracks: LocalTrack[], index: number, position = 0) => port().playFrom(name, source, tracks, index, position);

/** Plays an album here when the output is this browser. Whether its tracks can go in a playlist (in Music, not
 *  Incoming) the server says with each track's state. `copy`: the library each of its tracks is heard from, in this
 *  queue alone (`LocalTrack.from`). */
export async function playAlbumHere(source: string, album: string, title?: string, copy?: string): Promise<boolean> {
  if (!port().holdsQueue) return false;
  // Out of reach (lib/away): its tracks on this device alone. A server's own (decision 0098) is reached by the app.
  if (away() && !isServerSource(source)) {
    const got = await pickHere({ kind: 'album', source, id: album }, 'play', undefined, source);
    playQueue(got.tracks, 0, title ?? null);
    return true;
  }
  // The device's own (local mode, decision 0052): its album as the app lists it; a server's, as that server gives it.
  const r = source === DEVICE ? deviceAlbumView(album) : isServerSource(source) ? await serverAlbumView(source, album) : await albumView(source, album);
  if (!r.rows.length) throw new Said('That album has no tracks.');
  const rows = playable(r.rows);
  if (!rows.length) throw new Said('None of its tracks can be found.');
  playQueue(
    rows.map((x) => ({ source: r.source, id: x.id!, name: x.name ?? x.file, artist: x.artist, album: x.album, album_id: album, duration_secs: x.duration_secs, ...(copy ? { from: copy } : {}) })),
    0,
    title ?? r.title,
  );
  return true;
}

/** What plays where the output is now, to move it: the queue, the place in it and the position (s). */
const current = () => port().current();

/** Plays on `output` from now on, and moves what plays there: the queue from the playing track, at its position; the
 *  side that played stops. */
export async function moveTo(output: typeof prefs.output) {
  if (output === prefs.output) return;
  const was = current();
  // Both ends Cratarr's players, connected: by Cratarr's own handover, so every screen showing the one it left follows it
  // (lib/handoverEnds). Refused, the page's way.
  const ends = was ? handoverEnds(output, drivenName(), outputNow() === 'local', selfName(), playOn.players) : null;
  if (ends) {
    try {
      await playerCommand(ends.from, { command: 'handover', to: ends.to });
      pointAt(output);
      follow(output.startsWith('player:') ? ends.to : null);
      return;
    } catch {
      // As before: stopped there, played here.
    }
  }
  await port().leave(was);
  pointAt(output);
  follow(output.startsWith('player:') ? output.slice('player:'.length) : null);
  if (!was) return;
  playQueue(was.tracks, was.index, null, was.position > 1 ? was.position : 0, false, true);
}

/** Whether music plays (or waits, paused) where the music plays now: what a move would take along. */
export const hasMusic = () => current() !== null;

/** Plays on `output` from now on without moving anything there: what plays there plays on, and what played here pauses
 *  (the owner chose not to take that player over). */
export async function joinTo(output: typeof prefs.output) {
  if (output === prefs.output) return;
  await port().pauseToJoin();
  pointAt(output);
  follow(output.startsWith('player:') ? output.slice('player:'.length) : null);
}

/** The screen follows the music (0.10; the owner, 2026-10-30: "Every screen showing that player"): moved from the
 *  player this screen shows to `name` (a handover elsewhere), it shows and drives that one, as if chosen in Play On;
 *  nothing is moved or paused by it. */
export function followTo(name: string) {
  if (drivenName() === name) return;
  pointAt(`player:${name}`);
  follow(name);
}
if (typeof window !== 'undefined') {
  $effect.root(() => {
    // A screen driving a player whose music went to another since it began to: after it (a move told before this
    // screen chose that player is not followed, so choosing it again stays the owner's choice).
    let since = 0;
    let shown: string | null = null;
    $effect(() => {
      const name = drivenName();
      if (name !== shown) {
        shown = name;
        since = Date.now();
      }
      if (!name) return;
      const moved = (playOn.players.find((p) => p.name === name) as { moved_to?: { player: string; at: number } } | undefined)?.moved_to;
      if (!moved || moved.player === name) return;
      const atMs = moved.at > 1e12 ? moved.at : moved.at * 1000;
      if (atMs + 2000 < since) return;
      untrack(() => followTo(moved.player));
    });
  });
}

/** Moves the music here. */
export const toLocal = () => moveTo('local');
