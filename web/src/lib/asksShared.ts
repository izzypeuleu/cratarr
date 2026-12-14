/** S4.16 (SCENARIOS-S4): `ask`'s answer, one on its way at a time for `key`: an ask made while it is out shares it; the key is
 *  gone once it answers or fails, so the next ask goes out anew. (The Library's Type axis and the filter sheet's axes ask the same
 *  filter, and on speed-8's gate each waited its turn behind the other.) */
export function shared<T>(out: Map<string, Promise<T>>, key: string, ask: () => Promise<T>): Promise<T> {
  const going = out.get(key);
  if (going) return going;
  const p = ask().finally(() => out.delete(key));
  out.set(key, p);
  return p;
}
