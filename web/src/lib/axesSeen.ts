// The Filter sheet's axes as last read, per list on this device (0.18.6; the owner, 2026-12-02: "Why does the filter label come
// so late? It shows an emptiness"): shown at once when the sheet opens again, while the server counts them anew (decision 0061),
// then replaced in place. Kept for this visit only; a list told apart by everything its axes are read for.
const seen = new Map<string, unknown>();

/** What the axes of `list` are read for: the list in view, its server, the libraries left out. */
export const axesKey = (list: string, at: unknown, without: readonly string[] | undefined): string => JSON.stringify([list, at ?? null, [...(without ?? [])].sort()]);

/** The axes last read for `key`, if any. */
export const axesSeen = <T>(key: string): T | undefined => seen.get(key) as T | undefined;

/** The axes just read for `key`. */
export function sawAxes<T>(key: string, axes: T) {
  seen.set(key, axes);
}
