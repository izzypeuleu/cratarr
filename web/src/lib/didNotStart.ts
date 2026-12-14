// SCENARIOS-PF: a play that does not start says so (the owner, 2026-12-06: records spun and stopped with no word on the screen).
// Every way a play fails to start comes here: one line in the error tone, "<Record> did not start: <why>.", and one line in the
// server's log with the record and its reason (lib/pageLog's play part), even where the server logged its refusal already: a
// refusal and a play that did not start are two events. The error it gives back is `Shown`, so a caller's own toast never shows over it.
import { ApiError, NOT_HERE, TOO_LONG, UNREACHED, type Collection } from './api';
import type { PlayReason } from './generated/PlayReason';
import { playShown } from './pageLog';
import { Shown, toast } from './toast.svelte';
import { wasAborted } from './viewAsks.svelte';

/** Why, as the log names it (SCENARIOS-PF's reason codes): the server's own set, generated (api's page_errors PlayReason). */
export type Reason = PlayReason;

/** The play being started, named for a line said later by the player that took it (the app's report, PF11): its name and record. */
export const starting = { name: '', record: '' };

/** A play starts: `name` (record `record`) is what a later "did not start" names. */
export function startingPlay(name: string, record: string) {
  starting.name = name;
  starting.record = record;
}

/** What the log names as the record: an album's, a playlist's, a crate's or a label's id; an artist's id or name; tracks' first. */
export function recordOf(what: Collection): string {
  switch (what.kind) {
    case 'artist':
      return what.id ?? what.name;
    case 'tracks':
      return what.ids[0] ?? '';
    // The whole library, or its favourites: no one record, so the kind.
    case 'favourites':
    case 'library':
      return what.kind;
    default:
      return what.id;
  }
}

/** An error's why and reason: the server's words (refused), or the page's own for a server out of reach or too slow. */
export function whyOf(e: unknown): { why: string; reason: Reason } {
  if (e instanceof ApiError && e.message === UNREACHED) return { why: 'Cratarr is out of reach', reason: 'unreached' };
  if (e instanceof ApiError && e.message === TOO_LONG) return { why: TOO_LONG, reason: 'too-long' };
  if (e instanceof ApiError && e.message === NOT_HERE) return { why: 'Cratarr is out of reach and none of it is on this device', reason: 'nothing-here' };
  if (e instanceof ApiError && !e.generic) return { why: e.message, reason: 'refused' };
  if (e instanceof Error && !(e instanceof ApiError) && e.message) return { why: e.message, reason: 'refused' };
  return { why: 'it could not be started', reason: 'refused' };
}

/** Says that `name` (record `record`) did not start, and why; logs it. The error to throw on. */
export function didNotStart(name: string, record: string, why: string, reason: Reason, track: string | null = null): Shown {
  const words = `${name} did not start: ${why.replace(/[.\s]+$/, '')}.`;
  toast.show({ text: words, tone: 'error', logged: true });
  playShown(words, 'Play', { record, track, reason });
  return new Shown(words);
}

/** The app's last play that did not start, said (its report's `seq`): a report that comes again says nothing more. */
let heardSeq: number | null = null;
/** The words of a hold's line still standing (PF4): taken back when the app says the play sounds. */
let holdWords: string | null = null;

/** The app's reasons (SCENARIOS-PF's codes it sends); any other is the app's. */
const APP_REASONS = ['app', 'player-error', 'stream-unreached', 'stream-refused'] as const;
type AppReason = (typeof APP_REASONS)[number];
const appWords: Record<AppReason, (why: string) => string> = {
  app: (why) => `the app could not play it (${why})`,
  'player-error': (why) => `the player failed (${why})`,
  'stream-unreached': () => 'Cratarr did not answer; it plays when it does',
  'stream-refused': (why) => why,
};

/** The app's report of a play it could not start (PF11, its `notStarted` part): said and logged once, naming the play the page
 *  was starting. */
export function notStartedOf(n: unknown) {
  const o = n !== null && typeof n === 'object' ? (n as Record<string, unknown>) : null;
  if (!o) {
    // The play sounds: a hold's line goes (never "did not start" over music).
    if (holdWords && toast.current?.text === holdWords) toast.dismiss();
    holdWords = null;
    return;
  }
  if (typeof o.seq !== 'number' || typeof o.why !== 'string' || o.seq === heardSeq) return;
  heardSeq = o.seq;
  const track = typeof o.track === 'string' ? o.track : null;
  const reason: AppReason = APP_REASONS.includes(o.reason as AppReason) ? (o.reason as AppReason) : 'app';
  // A play from Cratarr the app names itself; else the one this page was starting.
  const named = typeof o.name === 'string';
  const name = named ? (o.name as string) : starting.name || 'The play';
  const record = (named && typeof o.record === 'string' ? o.record : starting.record) || track || name;
  const said = didNotStart(name, record, appWords[reason](o.why), reason, track);
  holdWords = reason === 'stream-unreached' ? said.message : null;
}

/** A start that failed with `e`: said and logged once (an error said already, or the user's own abort, passes as it is). */
export function notStarted(e: unknown, name: string, record: string, track: string | null = null): unknown {
  if (e instanceof Shown || wasAborted(e)) return e;
  const { why, reason } = whyOf(e);
  return didNotStart(name, record, why, reason, track);
}
