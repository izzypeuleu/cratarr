// A crate's own library rows (SCENARIOS-DC1b CU20.1; CU19's `CrateDef.off`): the libraries the account sees on the crate's server,
// each a switch of the crate's own, kept as the libraries it leaves out. A new crate draws from everything (2026-11-07). The rows are
// never the account's switch: the switch narrows after them. Pure, so the tests take it.
import type { LibrariesView } from './api';

/** One row: the switch's key (`source/library`), the library's id, name and use. */
export type CrateRow = { key: string; id: string; name: string; use: 'main' | 'incoming' | 'own' };

/** The rows of `source`'s libraries in use, in the server's order. */
export function libraryRows(view: LibrariesView | null, source: string): CrateRow[] {
  const s = view?.sources.find((x) => x.id === source);
  if (!s) return [];
  return s.server_libraries.flatMap((l) => {
    const use = s.libraries.find((x) => x.id === l.id)?.kind;
    return use ? [{ key: `${source}/${l.id}`, id: l.id, name: l.name, use }] : [];
  });
}

/** The crate's `off` after its row `key` is turned on or off: each library once. */
export const turned = (off: readonly string[], key: string, on: boolean): string[] => (on ? off.filter((k) => k !== key) : off.includes(key) ? [...off] : [...off, key]);
