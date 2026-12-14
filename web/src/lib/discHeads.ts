// A record's track list grouped by disc, pure (0.19.1, the owner, 2026-12-08): on a record of more than one disc, a heading where
// each disc starts and each track's number from 1 again on its disc; one disc, nothing (as Apple Music, Spotify, Plexamp and
// Roon). The discs are the record's places (`rows[].disc`, as the album's `discs` count them), a row with none on the first.

export type DiscHeads = {
  /** Where a disc starts in the list (its index) and which disc it is. */
  heads: Map<number, number>;
  /** Each row's number on its disc, from 1. */
  numbers: number[];
};

/** `rows` in the record's order. Null for a record of one disc. */
export function discHeads(rows: readonly { disc?: number | null }[]): DiscHeads | null {
  const discOf = (r: { disc?: number | null }) => r.disc ?? 1;
  if (new Set(rows.map(discOf)).size < 2) return null;
  const heads = new Map<number, number>();
  const numbers: number[] = [];
  const seen = new Map<number, number>();
  rows.forEach((r, i) => {
    const d = discOf(r);
    if (i === 0 || discOf(rows[i - 1]) !== d) heads.set(i, d);
    const n = (seen.get(d) ?? 0) + 1;
    seen.set(d, n);
    numbers.push(n);
  });
  return { heads, numbers };
}

/** A track of the record's list as the page has it (`ListTrack`): its disc and place, and its side where its source names one. */
export type ListPlace = { disc: number; position: number; side?: string };

/** A vinyl record's side headings (0.19.1, SCENARIOS-SD; the owner, 2026-12-08: "Disc 1 · Side A"): where each side starts in
 *  `rows` (the record's tracks in its order, or a part of them a search left), its heading. Only where `list` (Discogs' list of the
 *  record) names sides and holds every row at its place (`disc`, `track`), so the headings are the places the rows show; else null
 *  (a CD, a record placed by another list). "Side A" on a single disc, "Disc 1 · Side A" on more. */
export function sideHeads(rows: readonly { disc?: number | null; track?: number | null }[], list: readonly ListPlace[]): Map<number, string> | null {
  if (!rows.length || !list.some((t) => t.side)) return null;
  const at = new Map(list.map((t) => [`${t.disc}:${t.position}`, t]));
  const placed = rows.map((r) => (r.track == null ? undefined : at.get(`${r.disc ?? 1}:${r.track}`)));
  if (placed.some((t) => !t?.side)) return null;
  const several = new Set(list.map((t) => t.disc)).size > 1;
  const heads = new Map<number, string>();
  placed.forEach((t, i) => {
    const before = i > 0 ? placed[i - 1] : undefined;
    if (!before || before.disc !== t!.disc || before.side !== t!.side) heads.set(i, several ? `Disc ${t!.disc} · Side ${t!.side}` : `Side ${t!.side}`);
  });
  return heads;
}
