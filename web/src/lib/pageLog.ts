// LOG.2's page half (SCENARIOS-LOG.md LOG.2): the one function every error a page shows passes through (lib/toast's, lib/Notice's).
// Each with no server answer behind it is sent once, as soon as Cratarr can be reached: `POST /api/log/page {words, where, at}`,
// which the server logs at WARN as `page:`, with who and the device. Sent straight, never through lib/api: its failing changes no
// reach and shows nothing, so the route failing never reports itself (no loop), and nothing is asked of any other place. The
// server's own words are its line already: lib/api and lib/tasks tell them (`serverSaid`).
import { pageHere } from './addresses';
import { heard, partOf, queued, type PageError, type PlayPart } from './pageErrors';
import { notReached, reach, whenReached } from './reach.svelte';

let said: string[] = [];
let waiting: PageError[] = [];
let sending = false;

/** The server answered with these words (an error's answer, a job's end): a page showing them is its line already. */
export function serverSaid(words: string) {
  said = heard(said, words);
}

/** An error a page shows, `part` its component ("Toast", "Notice"): the page's own name goes before it. */
export function shown(words: string, part: string) {
  queue(words, part);
}

/** An error line a component draws in its own look, said as Notice's are: `{@attach shownLine(words, 'Part')}` on it says it
 *  once it shows, and again when its words change. */
export const shownLine = (words: string, part: string) => () => shown(words, part);

/** A play that did not start (SCENARIOS-PF, lib/didNotStart): its line, with its record and why; sent as the others are. */
export function playShown(words: string, part: string, play: PlayPart) {
  queue(words, part, play);
}

/** Queued to be sent, at once where Cratarr can be reached. */
function queue(words: string, part: string, play?: PlayPart) {
  waiting = queued(waiting, said, { words, where: partOf(`${pageHere()} · ${part}`), at: Date.now(), ...(play ? { play } : {}) });
  if (!reach.away) void send();
}

async function send() {
  if (sending) return;
  sending = true;
  try {
    while (waiting.length) {
      const e = waiting[0];
      const r = await fetch('/api/log/page', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(e) }).catch(() => null);
      // Not reached: it waits for Cratarr's next answer. Answered, refused too: sent, and never tried again.
      if (!r || notReached(r.status)) break;
      waiting = waiting.slice(1);
    }
  } finally {
    sending = false;
  }
}

whenReached.add(() => void send());
