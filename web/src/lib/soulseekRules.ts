// Soulseek in Cratarr (decision 0099 and its amendment), the page's rules, pure: what a record's row says where it
// stands, which can be ticked, how the list groups, and what Fetch sends. The server searches the requests approved in
// Cratarr by their record's list, finds folders that hold every track, and fetches only what is ticked.

import type { SoulseekState } from './generated/SoulseekState';
export type { SoulseekState };
export type SoulseekFolder = { user: string; dir: string; format: string; lossless: boolean; free_slot: boolean; queue: number; speed: number; extra: number; unchecked?: string | null };
/** A track of the record's list, by its disc and place. */
export type SoulseekTrack = { disc: number; position: number; title: string; length_ms?: number | null };
/** A track's passing file held for the record (SKR2.2); taken by hand, who and when (SKR3.3). */
export type SoulseekHeld = { disc: number; position: number; path: string; user: string; dir: string; note?: string | null; taken?: { by: string; at: number } | null };
/** A track's copy a rule refused (SKR2.4), with why; `kept` where it waits for an administrator's word (SKR3.5). */
export type SoulseekRefused = { disc: number; position: number; user: string; dir: string; file: string; why: string; kept?: string | null };
export type SoulseekItem = {
  id: string;
  /** The catalogue's record it fetches (`record`: its number, 0 for an item 0.16 kept), named as the record is, and the approved
   *  Request it fetches (every one is one: decision 0099's amendment), as the server keeps them. */
  record: { record: number; artist: string; album: string; year?: number | null; request: number };
  state: SoulseekState;
  folders: SoulseekFolder[];
  /** The folder to be fetched (its place in `folders`). */
  chosen?: number | null;
  /** Users who failed it: never asked again. */
  failed: string[];
  /** Searches in a row that found nothing, and when it is searched again (epoch s; 0: due). */
  misses: number;
  due: number;
  why?: string | null;
  /** How far its fetch is, 0 to 100. */
  percent: number;
  /** Where it was put, in its Incoming library. */
  placed?: string | null;
  /** Folders set aside, each file's why. */
  set_aside: { user: string; path: string; why: Record<string, string> }[];
  /** slskd's batch asked for or downloading. */
  batch?: string | null;
  /** Picked by Cratarr itself, its folder certain (round 1.3): it reads as any picked record. */
  auto?: boolean;
  /** Its list's tracks, those whose files are held, and the copies refused (SKR2, SKR3). */
  tracks?: SoulseekTrack[];
  held?: SoulseekHeld[];
  refused?: SoulseekRefused[];
};
export type SoulseekView = { items: SoulseekItem[]; library?: string | null; /** Its items not yet placed (0.19.8): what the page says is wanted. */ wanted: number };

/** A folder as a line: what could not be checked (found by titles alone, R33), its format, how soon (a free slot, else its
 * queue), its extra files, whose. */
export function folderLine(f: SoulseekFolder): string {
  const mb = f.speed > 0 ? `${(f.speed / 1_000_000).toFixed(1)} MB/s` : null;
  return [f.unchecked, f.format.toUpperCase(), f.free_slot ? 'free slot' : `queue ${f.queue}`, mb, f.extra ? `${f.extra} extra file${f.extra === 1 ? '' : 's'}` : null, f.user]
    .filter(Boolean)
    .join(' · ');
}

/** When it is tried again, from `now` (epoch s): "again in 5 minutes", "again in 4 hours", "again tomorrow"; none when due. Under
 *  an hour it counts minutes (the owner, 2026-12-06: a hold of five minutes read "within the hour"); Soulseek's list and Health's
 *  missing tracks say it by this one rule. */
export function againIn(due: number | undefined, now: number): string | null {
  if (!due || due <= now) return null;
  const m = Math.round((due - now) / 60);
  if (m <= 1) return 'again in a minute';
  if (m < 60) return `again in ${m} minutes`;
  const h = Math.round((due - now) / 3600);
  if (h < 20) return `again in ${h} hour${h === 1 ? '' : 's'}`;
  const d = Math.round(h / 24);
  return d <= 1 ? 'again tomorrow' : `again in ${d} days`;
}

/** Held on its way: slskd or AcoustID could not be asked, and it is tried again at `due` (the server's `hold`). */
const held = (i: SoulseekItem, now: number) => !!i.why && i.due > now && (i.state === 'approved' || i.state === 'fetching' || i.state === 'checking');

/** What a user's picked record held by the disk floor says (the server's `SHORT_OF_SPACE`). */
const SHORT_OF_SPACE = 'The server is short of space';

/** The words a found record waiting for its asker's room or for space keeps (the Want's own, `requests::WAITS_FOR_*`). */
const WAITS = ['Waits for room', 'Waits for space'];

/** The user whose other record holds a picked one's turn (never two of one user at once), worked out from the list. */
function waitingFor(i: SoulseekItem, items: readonly SoulseekItem[]): string | null {
  const user = i.folders[i.chosen ?? 0]?.user;
  const busy = (o: SoulseekItem) => o.id !== i.id && (o.state === 'fetching' || (o.state === 'approved' && !!o.batch)) && o.folders[o.chosen ?? 0]?.user === user;
  return user && !i.batch && items.some(busy) ? user : null;
}

/** A refusal's reason in one word (SKR3.2), as the item's line counts them: the server's words for each rule. */
export function refusalWord(why: string): string {
  if (why.startsWith('Not lossless')) return 'lossy';
  if (why.startsWith('Re-encoded')) return 're-encoded';
  if (why.startsWith('AcoustID knows')) return 'recording';
  if (/ s (longer|shorter) than the recording/.test(why)) return 'length';
  if (/not in Soulseek's folder/i.test(why)) return 'missing';
  if (/would not decode/.test(why)) return 'damaged';
  return 'refused';
}

const sameTrack = (a: { disc: number; position: number }, b: { disc: number; position: number }) => a.disc === b.disc && a.position === b.position;

/** A track's standing (SKR3.2): its file held; taken by hand; a refused copy waiting for an administrator's word (`waits`); refused
 *  and looked for again; or looked for. Each refused track with its own reason: the kept copy's, else its latest refusal's. */
export type TrackLine = { disc: number; position: number; title: string; state: 'held' | 'taken' | 'waits' | 'refused' | 'missing'; line: string };

/** Its tracks' lines (SKR3.2), in the list's order; none where nothing is held or refused (a whole folder fetches as one). */
export function trackLines(i: SoulseekItem): TrackLine[] {
  const held = i.held ?? [];
  const refused = i.refused ?? [];
  if (!held.length && !refused.length) return [];
  return (i.tracks ?? []).map((t) => {
    const base = { disc: t.disc, position: t.position, title: t.title };
    const h = held.find((x) => sameTrack(x, t));
    if (h?.taken) return { ...base, state: 'taken', line: `Taken by hand by ${h.taken.by}: ${h.note ?? 'refused'}` };
    if (h) return { ...base, state: 'held', line: h.note ? `Held · ${h.note}` : 'Held' };
    const mine = refused.filter((r) => sameTrack(r, t));
    const kept = mine.find((r) => r.kept);
    if (kept) return { ...base, state: 'waits', line: `${kept.why} · ${kept.user} · waits for your word, other copies still looked for` };
    const last = mine[mine.length - 1];
    return last ? { ...base, state: 'refused', line: `Looked for again · last refused: ${last.why}` } : { ...base, state: 'missing', line: 'Looked for' };
  });
}

/** The item's word on its refused tracks (SKR3.2): how many, why in one word each, and whether one waits for a word. None when
 *  no track is refused now. */
export function refusedLine(i: SoulseekItem): string | null {
  const held = i.held ?? [];
  const open = (i.refused ?? []).filter((r) => !held.some((h) => sameTrack(h, r)));
  const tracks = new Map<string, string>();
  for (const r of open) tracks.set(`${r.disc}-${r.position}`, refusalWord(r.why));
  if (!tracks.size) return null;
  const words = [...new Set(tracks.values())].join(', ');
  const waits = open.some((r) => r.kept);
  return `${tracks.size} track${tracks.size === 1 ? '' : 's'} refused: ${words}${waits ? ' · waits for your word, still looking' : ''}`;
}

/** Its row's line: the artist and year, then where it stands; `items`, the list it is in. */
export function itemLine(i: SoulseekItem, now = Math.floor(Date.now() / 1000), items: readonly SoulseekItem[] = []): string {
  const head = [i.record.artist, i.record.year ? String(i.record.year) : null];
  const best = i.folders[i.chosen ?? 0];
  const where = ((): (string | null)[] => {
    if (held(i, now)) return [i.why ?? null, againIn(i.due, now)];
    switch (i.state) {
      case 'waiting':
        return i.misses ? ['Not found', i.misses > 1 ? `${i.misses} times` : null, againIn(i.due, now)] : ['Waiting to be searched'];
      case 'searching':
        return ['Looking for it'];
      case 'found':
        return [best ? folderLine(best) : 'Found', i.why && WAITS.includes(i.why) ? i.why : null];
      case 'approved': {
        // Held by the disk floor (AL03.2): its own words, as its request reads them (`word_in`), never its user's other record.
        if (i.why === SHORT_OF_SPACE) return [i.why];
        const user = waitingFor(i, items);
        return [user ? `Waiting for ${user}'s other record` : 'To be fetched'];
      }
      case 'fetching':
        return [`Fetching · ${Math.round(i.percent)}%`];
      case 'checking':
        return ['Checking its files'];
      case 'placed':
        return ['In Incoming'];
      case 'stuck':
        return [i.why || 'Stuck'];
    }
  })();
  const aside = i.set_aside.length ? `${i.set_aside.length} folder${i.set_aside.length === 1 ? '' : 's'} set aside` : null;
  return [...head, ...where, refusedLine(i), aside].filter(Boolean).join(' · ');
}

/** The record an item fetches, as lists serve it (`al-<n>`, W12): its row's cover and its page. None for an item 0.16 kept,
 *  which named its release group instead. */
export const recordOf = (i: Pick<SoulseekItem, 'record'>): string | null => (i.record.record > 0 ? `al-${i.record.record}` : null);

/** Only a found record with a folder can be ticked; nothing is fetched without a tick. */
export const tickable = (i: SoulseekItem) => i.state === 'found' && i.folders.length > 0;
/** Search now: one waiting for its next search, or stuck. */
export const searchable = (i: SoulseekItem) => i.state === 'waiting' || i.state === 'stuck';
/** Its row's tone: stuck said so; not found yet, or held, a warning. */
export const itemTone = (i: SoulseekItem, now = Math.floor(Date.now() / 1000)): 'bad' | 'warn' | null =>
  i.state === 'stuck' ? 'bad' : (i.state === 'waiting' && i.misses) || held(i, now) ? 'warn' : null;

/** The list's groups (the owner, 2026-11-20), in this order: what is looked for, found (to tick), on its way (only what is really
 *  coming), not found yet, stuck, and Done: placed, kept as history, folded at the end. */
export const GROUPS: { title: string; states: SoulseekState[]; folded?: true }[] = [
  { title: 'Looking for it', states: ['searching'] },
  { title: 'Found', states: ['found'] },
  { title: 'On its way', states: ['approved', 'fetching', 'checking'] },
  { title: 'Not found yet', states: ['waiting'] },
  { title: 'Stuck', states: ['stuck'] },
  { title: 'Done', states: ['placed'], folded: true },
];

/** The list in its groups: each item in its state's group, an empty group left out. Within a group as the list holds them (as
 *  asked); Done newest first. */
export function grouped<T extends Pick<SoulseekItem, 'state'>>(items: readonly T[]): { title: string; folded: boolean; items: T[] }[] {
  return GROUPS.map((g) => {
    const these = items.filter((i) => g.states.includes(i.state));
    return { title: g.title, folded: !!g.folded, items: g.folded ? these.reverse() : these };
  }).filter((g) => g.items.length);
}

/** What Fetch sends: the ticked found records, each with the folder picked for it (else the server's best). */
export function approvePayload(items: readonly SoulseekItem[], ticked: ReadonlySet<string>, picks: Readonly<Record<string, number>>): { id: string; folder?: number }[] {
  return items.filter((i) => ticked.has(i.id) && tickable(i)).map((i) => (i.id in picks ? { id: i.id, folder: picks[i.id] } : { id: i.id }));
}

/** Whether the list is asked again soon: a search or a fetch under way. One held has nothing to show until its time. */
export const underWay = (v: Pick<SoulseekView, 'items'> | null, now = Math.floor(Date.now() / 1000)) =>
  !!v?.items.some((i) => (i.state === 'searching' || i.state === 'approved' || i.state === 'fetching' || i.state === 'checking') && !held(i, now));
