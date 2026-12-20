// Single-track replacement (0.9.8, the routes; the owner: an album missing a track gets it one at a time when the whole
// album cannot be had): the album's release as MusicBrainz has it (which tracks are there), one Soulseek search for a
// track, its candidates, one fetched and checked (decoded whole, its length, AcoustID naming that recording), then added
// to the album's folder, tagged from MusicBrainz, with Undo. Administrators only.
import type { FileRun, Task } from './api';
import { Said } from './said';

export type ReleaseTrack = {
  disc: number;
  position: number;
  title: string;
  artist: string | null;
  lengthMs: number | null;
  recording: string;
  have: { source: string; id: string } | null;
};
export type Release = { release: string; title: string; artist: string | null; year: number | null; tracks: ReleaseTrack[] };
/** A Soulseek copy as a search offers it, numbered from 0, the best first (slskd::candidates). */
import type { SoulseekCopy as Candidate } from './generated/SoulseekCopy';
export type { Candidate };
import type { TrackSearch as Search } from './generated/TrackSearch';
export type { Search };
/** A copy as its row says it: its format (lossless with its depth and rate), size, slot and who has it. */
export const copyLine = (c: Candidate) =>
  [
    c.lossless ? [c.format, c.bitDepth && c.sampleRate ? `${c.bitDepth}/${Math.round(c.sampleRate / 100) / 10}` : null].filter(Boolean).join(' ') : `${c.format} ${c.bitrate ?? ''} kbps`,
    `${(c.size / 1048576).toFixed(c.size < 10485760 ? 1 : 0)} MB`,
    c.freeSlot ? 'free slot' : c.queue !== null ? `${c.queue} waiting` : null,
    c.user,
  ]
    .filter(Boolean)
    .join(' · ');
import type { TrackFetch as Fetch } from './generated/TrackFetch';
export type { Fetch };

async function call<T>(path: string, method = 'GET', body?: unknown): Promise<T> {
  const r = await fetch(path, body === undefined ? { method } : { method, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  if (!r.ok) {
    let why = '';
    try {
      why = (await r.json()).error ?? '';
    } catch {
      /* no words */
    }
    throw Object.assign(new Error(why || (r.status === 404 ? 'This Cratarr cannot do that yet.' : `Cratarr said ${r.status}.`)), { status: r.status });
  }
  return r.status === 204 ? (undefined as T) : r.json();
}
const enc = encodeURIComponent;

/** An album's release as Cratarr keeps it (SCENARIOS-LOOKUPS LK.B2): read where kept; else opened (an administrator's
 *  `POST`), which answers it where kept or begins its job, followed by its id until it ends, and then read. */
export async function getRelease(source: string, album: string): Promise<Release> {
  const path = `/api/albums/${enc(source)}/${enc(album)}/release`;
  try {
    return await call<Release>(path);
  } catch (e) {
    if ((e as { status?: number }).status !== 404) throw e;
  }
  const opened = await call<Release | { task: Task }>(path, 'POST');
  if (!('task' in opened)) return opened;
  const { tasks } = await import('./tasks.svelte');
  const ended = await tasks.ended(opened.task);
  if (ended.error) throw new Said(ended.error);
  return call<Release>(path);
}
/** A release read once and kept (Health's Work through reads the next album's ahead, and an album opened in Health's
 *  panel reads its missing tracks): forgotten when a track is added to the album, or the answer failed. */
const releases = new Map<string, Promise<Release>>();
export function releaseOf(source: string, album: string): Promise<Release> {
  const key = `${source}/${album}`;
  let p = releases.get(key);
  if (!p) {
    p = getRelease(source, album);
    p.catch(() => releases.delete(key));
    releases.set(key, p);
  }
  return p;
}
export const forgetRelease = (source: string, album: string) => void releases.delete(`${source}/${album}`);
import type { TrackSearchStarted } from './generated/TrackSearchStarted';
export const searchTrack = (album: { source: string; id: string }, recording: string, replace?: { source: string; id: string }) =>
  call<TrackSearchStarted>('/api/track-search', 'POST', { album, recording, ...(replace ? { replace } : {}) });
export const getSearch = (id: string) => call<Search>(`/api/track-search/${enc(id)}`);
/** An audio file in Cratarr's own download folder (0.10; administrators'): what its tags say, where they say it. */
import type { DownloadsFile as TrackFile } from './generated/DownloadsFile';
export type { TrackFile };
/** The files there, the best match for `q` first. */
export const getTrackFiles = (q: string) => call<TrackFile[]>(`/api/track-files?${new URLSearchParams({ q })}`);
import type { TrackFetchStarted } from './generated/TrackFetchStarted';
/** A file taken for a missing track: copied (never moved) and checked as a Soulseek copy is, the same fetch from then on. */
export const fetchFile = (path: string, album: { source: string; id: string }, recording: string, replace?: { source: string; id: string }) =>
  call<TrackFetchStarted>('/api/track-files/fetch', 'POST', { path, album, recording, ...(replace ? { replace } : {}) });
export const fetchCandidate = (search: string, candidate: number) => call<TrackFetchStarted>(`/api/track-search/${enc(search)}/fetch`, 'POST', { candidate });
export const getFetch = (id: string) => call<Fetch>(`/api/track-fetch/${enc(id)}`);
export const dropFetch = (id: string) => call<void>(`/api/track-fetch/${enc(id)}`, 'DELETE');
/** A run on the one path (0.14): the copy chosen is the yes, its Undo the run's (lib/fileRuns whenWritten). */
export const addFetched = (id: string) => call<FileRun>(`/api/track-fetch/${enc(id)}/add`, 'POST', {});

// Many at once, you approve (0.13; the owner, 2026-10-31: "Bulk search, you approve", decision 0080 amended): the ticked
// albums' missing tracks looked for in turn (one Soulseek search at a time), the best copy of each chosen; nothing goes
// in until it is ticked and approved, each then fetched, checked and added as one is by hand (lib/trackIntake).
import type { IntakeState } from './generated/IntakeState';
import type { IntakeItem } from './generated/IntakeItem';
import type { Intake } from './generated/Intake';
export type { IntakeState, IntakeItem, Intake };
export const startIntake = (albums: string[]) => call<Intake>('/api/track-intake', 'POST', { albums });
export const getIntake = () => call<Intake>('/api/track-intake');
export const approveIntake = (items: { id: string; candidate?: number }[]) => call<void>('/api/track-intake/approve', 'POST', { items });
export const dropIntake = (id: string) => call<void>(`/api/track-intake/${enc(id)}`, 'DELETE');
export const clearIntake = () => call<void>('/api/track-intake', 'DELETE');
/** Looked for now, whatever its wait (0.15: Search now). */
export const searchIntakeNow = (id: string) => call<Intake>(`/api/track-intake/${enc(id)}/now`, 'POST');
