// LOG.2's page half (SCENARIOS-LOG.md LOG.2): what the page sends of the errors it shows with no server answer behind them, to
// the server's log, once (lib/pageLog sends it). Pure: its table is tests/isolated/page-errors.test.ts.

import type { PlayReason } from './generated/PlayReason';

/** What is sent: the words as shown, the page and its part, and when (ms). */
export type PageError = { words: string; where: string; at: number; play?: PlayPart };
/** A play that did not start (SCENARIOS-PF): its record, its first track where there is one, and why (lib/didNotStart's codes). */
export type PlayPart = { record: string; track: string | null; reason: PlayReason };

/** The server's own words kept to tell them from the page's: the last fifty. */
export const HEARD = 50;
/** `where`'s most (the server cuts there too). */
const PART = 100;

/** A page name and a component, no more (LOG.2's Never: a secret or a file's path in `where`): a part naming a path or an address
 *  goes. */
export function partOf(where: string): string {
  return where
    .split('·')
    .map((s) => s.trim())
    .filter((s) => s && !/[\\/]/.test(s))
    .join(' · ')
    .slice(0, PART);
}

/** The server's words, heard in an answer or a job's end: kept, the newest last, so the page showing them is known as the server's
 *  line already (LOG.1, LOG.3). */
export function heard(said: readonly string[], words: string, most = HEARD): string[] {
  return [...said.filter((w) => w !== words), words].slice(-most);
}

/** What waits to be sent once `e` is shown: not where it has no words, or they are the server's own, or the same words from the same
 *  part wait already (sent once). A play that did not start goes though the server said its words: a refusal and a play that did not
 *  start are two events (SCENARIOS-PF). */
export function queued(waiting: readonly PageError[], said: readonly string[], e: PageError): PageError[] {
  if (!e.words.trim() || (!e.play && said.includes(e.words)) || waiting.some((w) => w.words === e.words && w.where === e.where)) return [...waiting];
  return [...waiting, e];
}
