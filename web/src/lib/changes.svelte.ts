// What changed while this page was away (decision 0087): Cratarr's change log read from the last change seen, on every
// reconnect, once what waited in the outbox is sent, and every minute while the page is looked at. What changed is told
// as the live channel's `changed` (lib/events), `{ area, ids }` (ids null: all of the area), so the views that read a
// list again on the server's word read it again here too. Only where the server keeps a log (its `changes`).
import { accountKey, whenAccount } from './account';
import { getChanges } from './api';
import { can } from './capabilities.svelte';
import { readChanges, type Refresh } from './changeLog';
import { indexShown, indexStands, indexSync } from './deviceSync.svelte';
import { emit } from './events.svelte';
import { keep, readKept } from './keptStore';
import { whenSent } from './later.svelte';
import { reach, whenAway, whenReached } from './reach.svelte';

/** The log's kinds the page shows, and the `changed` area each is told as; records and artists as the live channel tells them,
 *  `{ rev, ids }` (SCENARIOS-DC1 LV9, SCENARIOS-DC3 LVA.2: the one page cache reads them by kind, lib/cache.svelte). */
const AREAS: Record<string, string> = { playlist: 'playlists', favourite: 'favourites', rating: 'ratings', excluded: 'excluded' };
const RECORD = 'record';
const ARTIST = 'artist';
const CACHED = [RECORD, ARTIST];
const KINDS = [...Object.keys(AREAS), ...CACHED];
const EVERY_MS = 60_000;
/** Pages of the log read in one go at most (a long time away: the rest next time). */
const PAGES = 20;

const REV = 'changes-rev';
/** The last change seen, per account (lib/account's key; the owner, 2026-11-02: with one for the device, an account
 *  signing in after another read only what changed after the other's). One new here starts from nothing, as a fresh
 *  device does. */
let revs: Record<string, number> = {};
/** The one rev kept before 0.13: the account known first's. */
let before: number | null = null;
const known =
  typeof window === 'undefined'
    ? Promise.resolve()
    : readKept<unknown>(REV).then((v) => {
        if (typeof v === 'number') before = v;
        else if (v && typeof v === 'object') revs = { ...(v as Record<string, number>) };
      });
let reading = false;
/** Whether the log is owed a read (decision 0087's reconnect): from the page's start until a read of it is done, again
 *  once Cratarr was out of reach, and after a read that failed. lib/reach's whenReached runs at every answer, and reads the
 *  log only where it is owed (the repository audit of 2026-12-10, item 6: every answer read it again). */
let owed = true;

/** Reads the log from the last change seen and tells what changed. The first time (no change seen yet) it only takes
 *  where the log stands: the page has just read everything. */
export async function readChangesNow() {
  await known;
  // The account's index read first: a read at its sign-in tells the log where that index stands, not that there is none.
  await indexShown();
  const account = accountKey();
  if (reading || account === null || reach.away || can('changes') !== true) return;
  reading = true;
  owed = false;
  try {
    if (before !== null) {
      revs[account] ??= before;
      before = null;
    }
    const first = revs[account] === undefined;
    const refresh: Refresh = new Map();
    for (let page = 0; page < PAGES; page++) {
      const answer = await getChanges(revs[account] ?? 0, KINDS, indexSync.rev);
      if (page === 0) void indexStands(answer.index);
      const r = readChanges(KINDS, answer, refresh);
      revs[account] = r.rev;
      if (!r.more) break;
    }
    await keep(REV, revs);
    if (first) return;
    for (const [kind, ids] of refresh) {
      // A record's or an artist's ops told as changed: its read answers a merged one as the one it went into (or names it), and one
      // gone in the server's words or its tombstone's.
      if (CACHED.includes(kind)) emit('changed', ids === 'all' ? { rev: revs[account], reset: kind } : { rev: revs[account], ids: [...ids].map((id) => ({ id, op: 'changed' })) });
      else emit('changed', { area: AREAS[kind], ids: ids === 'all' ? null : [...ids] });
    }
  } catch {
    // Next time: Cratarr's next answer reads it.
    owed = true;
  } finally {
    reading = false;
  }
}

if (typeof window !== 'undefined') {
  whenAway.add(() => (owed = true));
  whenReached.add(() => {
    if (owed) void readChangesNow();
  });
  whenSent.add(() => void readChangesNow());
  whenAccount.add(() => void readChangesNow());
  setInterval(() => !document.hidden && void readChangesNow(), EVERY_MS);
  void readChangesNow();
}
