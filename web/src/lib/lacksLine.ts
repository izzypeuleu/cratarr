/** An Incoming record's card line for what it lacks of what the library requires (the owner, 2026-10-24), from the server's
 *  words (`Lacks::words`): "Missing" before the rest, and a source said only as "No source" (issue #3; the owner, 0.19.8: "No
 *  source, only when none at all"), after them. Nothing lacked, nothing said. */
export function lacksLine(words: readonly string[]): string {
  const missing = words.filter((w) => w !== 'source');
  return [missing.length ? `Missing ${missing.join(', ')}` : null, words.includes('source') ? 'No source' : null].filter(Boolean).join(' · ');
}
