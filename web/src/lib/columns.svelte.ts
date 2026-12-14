// Columns where there is room (decision 0042): each kind of list has its columns in the owner's order (View), and a
// list shows as many from the top of it as its own width allows, each at least its own width; the rest stay hidden. A
// list measures itself, not the window: a panel beside the page and one over it differ.

import { prefs } from './prefs.svelte';
import { COLUMNS, type Column, type ColumnKind } from './lists';

// Each list's columns are the one table's (lib/lists: kept under the key their order is saved as).
export { COLUMNS, columnOrder, type Column, type ColumnKind } from './lists';

/** What a row keeps for itself before any column: its cover, its title at a readable width, its time and its menu. */
const OWN: Record<ColumnKind, number> = { tracks: 60 + 280 + 52 + 40 + 40, albums: 48 + 280 + 40 + 30, playlists: 240 + 52 + 40 + 30, composers: 48 + 240 + 30 };
/** Between two columns. */
export const COLUMN_GAP = 16;

/** A kind's columns in the owner's order; a column they have not placed yet comes last. */
export function ordered(kind: ColumnKind): Column[] {
  const all = COLUMNS[kind];
  const order = prefs.columns[kind] ?? [];
  return [...order.flatMap((id) => all.filter((c) => c.id === id)), ...all.filter((c) => !order.includes(c.id))];
}

/** The columns a list of this width shows: from the top of the order, as long as the next one fits. `has`: whether the
 *  list knows a column's values (a server's playlist has no plays). */
export function fit(kind: ColumnKind, width: number, has: (id: string) => boolean = () => true): Column[] {
  let room = width - OWN[kind];
  const out: Column[] = [];
  for (const c of ordered(kind).filter((c) => has(c.id))) {
    if (room < c.width + COLUMN_GAP) break;
    room -= c.width + COLUMN_GAP;
    out.push(c);
  }
  return out;
}

/** The owner's order for a kind (dragged in View). */
export function setOrder(kind: ColumnKind, ids: string[]) {
  prefs.columns = { ...prefs.columns, [kind]: ids };
}
