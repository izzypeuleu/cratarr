// A card's thirty seconds, the part that is not Svelte's: which play is the one that counts, and the addresses the page has been
// given. Both are what a tap can race against — a second card tapped while the first still resolves, a stop while one is pending, an
// address Deezer signed that is spent by the time the card is played again — so they are here, in plain TypeScript, where a test can
// reach them (the page's own stores are runes, which need Svelte's compiler; this does not).

/** How long an address is kept: ten minutes, as the server keeps its answer (`deezer::KEPT_SECS`). Deezer signs a preview for a
 *  while of its own — about a quarter of an hour from the answer (`hdnea=exp=…`) — so a longer keep would play nothing. */
export const KEEP_MS = 600_000;

/** The plays in flight, by their token: only the last one counts. */
export class Hearing {
  /** The play that counts: raised by each tap and by every stop, so an answer that comes late is dropped (its token no longer
   *  matches) rather than playing over the card tapped after it. */
  #token = 0;
  /** The addresses resolved, by the card's key, and when they were: read again past `KEEP_MS`. */
  readonly #urls = new Map<string, { url: string; at: number }>();

  /** How long an address is kept (a page may shorten it, a test needs to). */
  keep = KEEP_MS;

  /** A play's own token: the one that counts until the next tap or stop. */
  begin(): number {
    return ++this.#token;
  }

  /** Whether `token` is still the play that counts: false once another card was tapped, or a stop came. */
  current(token: number): boolean {
    return token === this.#token;
  }

  /** A stop (a tap on what plays): every play still waiting is no longer the one that counts. */
  stop(): number {
    return ++this.#token;
  }

  /** The address kept for a card, if it is still good at `now`; past its keep it is forgotten, so the card asks again. */
  url(key: string, now: number): string | null {
    const kept = this.#urls.get(key);
    if (!kept) return null;
    if (now - kept.at >= this.keep) {
      this.#urls.delete(key);
      return null;
    }
    return kept.url;
  }

  /** Keeps an address for a card, from `now`. */
  keepUrl(key: string, url: string, now: number) {
    this.#urls.set(key, { url, at: now });
  }

  /** Forgets a card's address: a play that failed says the signed address is spent, so the next tap asks the server again. */
  forget(key: string) {
    this.#urls.delete(key);
  }

  /** Forgets a card's address only while `token` is still the play that counts: a play the next tap stopped (its pause, its own
   *  src) says nothing of an address it never spent, so the newer tap plays the one kept. False: nothing was forgotten. */
  forgetIf(token: number, key: string): boolean {
    if (!this.current(token)) return false;
    this.#urls.delete(key);
    return true;
  }
}
