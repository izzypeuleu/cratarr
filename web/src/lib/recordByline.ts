// A record card's second line (the owner, 2026-12-20, by question: "Artist, then performers"): its artist, then a classical
// record's performers (0.10: conductor, orchestra, soloists) as CRD-3 caps them, at most two names and "+n" ("Brahms · Kempff",
// "Moby · Budapest Art Orchestra"); the artist alone without performers. Every card names the record's artists, classical too
// (the owner, 11-21). Pure.

/** The performers a card names before "+n" (CRD-3). */
const NAMED = 2;

export function recordByline(a: { artist?: string | null; performers?: readonly string[] | null }): string {
  const who = a.performers ?? [];
  const more = who.length > NAMED ? ` +${who.length - NAMED}` : '';
  return [a.artist ?? 'Unknown artist', ...who.slice(0, NAMED)].join(' · ') + more;
}
