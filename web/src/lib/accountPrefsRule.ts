// The rule of the preferences on the account (decision 0101 point 14, lib/accountPrefs): per preference the latest
// change wins, the whole value; a device sends what changed on it, and takes the server's otherwise. Pure, so the tests
// take it as it is.

/** Whose copy of the preferences this is, each account having its own on the device, and when each in it changed here
 *  (epoch ms; none for a default, nothing of the account's to send). `account`: the account's key (lib/account); null:
 *  nobody's, with no account to send to. */
export type Copy<K extends string> = { account: string | null; changed: Partial<Record<K, number>> };

/** One preference as this device's copy (changed at `mine`) meets the account's (`held`; none: the server holds none):
 *  'take', the account's becomes this device's (it is later, or as late); 'send', this device's goes to the account
 *  (later, or the server holds none); null, neither has anything (a default here, none there). */
export function meet(held: { changed: number } | undefined, mine: number | undefined): 'take' | 'send' | null {
  if (held && held.changed >= (mine ?? 0)) return 'take';
  return mine === undefined ? null : 'send';
}

/** What a device does after sending a preference that failed (LI10 (3)): 'take', the server refused it (an answer of 4xx with its
 *  words: LI9's library no library is now), so the account's value becomes this device's and the refused one is never sent again;
 *  'wait', it was not reached (no answer, or none with words), so it goes at the next compare. */
export function afterSend(e: unknown): 'take' | 'wait' {
  const a = e as { generic?: unknown; status?: unknown } | null;
  return !!a && typeof a === 'object' && a.generic === false && typeof a.status === 'number' && a.status >= 400 && a.status < 500 ? 'take' : 'wait';
}

/** What a device does with the server's answer to a preference it sent (each value as `canon` reads it: `sent`, what went;
 *  `held`, what the server holds afterwards; `now`, this device's value now): 'adopt', the server holds what went, so its
 *  time becomes this device's; 'take', the server holds a later change of another device's, which becomes this device's;
 *  'keep', this device's value changed again meanwhile, and nothing of the answer is taken. */
export function afterAnswer(sent: string, held: string, now: string): 'adopt' | 'take' | 'keep' {
  // Changed again here while it was on its way: that change goes next, with its own time. The answer's time taken for it
  // would date it as the older one, and the server would keep the older value (a pick, then Back at once).
  if (now !== sent) return 'keep';
  return held === sent ? 'adopt' : 'take';
}

/** A value as JSON with its objects' keys in order, so that one value reads the same however it was put together (the
 *  server's copy and this device's). */
export const canon = (value: unknown): string =>
  JSON.stringify(value, (_, v: unknown) =>
    v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : v,
  ) ?? 'null';
