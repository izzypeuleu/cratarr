// Requests' lists (decision 0070; the fetchers as siblings, decision 0099's amendment), pure: which lists there are and
// which one sees.
import type { IconName } from './Icon.svelte';
import type { SoulseekState } from './generated/SoulseekState';

export type RequestsList = 'mine' | 'lidarr' | 'soulseek';
/** `label`: the row on the Requests page; `name`: short, the panel's breadcrumb (the owner, 2026-10-26: Requests ›
 *  Queue, not Requests › Waiting for an answer; as Health's). */
export const REQUESTS_LISTS: { id: RequestsList; label: string; name: string; icon: IconName }[] = [
  { id: 'mine', label: 'Your requests', name: 'Yours', icon: 'user' },
  // The fetchers, siblings (decision 0099's amendment; the owner, 2026-11-03: "they are still siblings from our point of
  // view"): each its own list where it is connected, the same shape: what it fetches now, what it has not found yet.
  // Lidarr's was "Monitor". Soulseek's ticks what is fetched: administrators' only.
  { id: 'lidarr', label: 'Lidarr', name: 'Lidarr', icon: 'download' },
  { id: 'soulseek', label: 'Soulseek', name: 'Soulseek', icon: 'download' },
];
/** The lists one sees: one's own; each fetcher's where it is connected, Soulseek's only for administrators. */
export const listsShown = (admin: boolean, fetchers: readonly string[]) =>
  REQUESTS_LISTS.filter((l) => (l.id !== 'lidarr' || fetchers.includes('lidarr')) && (l.id !== 'soulseek' || (admin && fetchers.includes('soulseek'))));

const count = (n: number, one: string, many: string) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** Your requests' line: the server's totals of them and of those waiting (0.19.8), never the list's length, which is
 *  its newest 200. */
export function mineLine(t: { mine: number; mine_waiting: number }): string {
  if (!t.mine) return 'None yet';
  return [count(t.mine, 'request', 'requests'), t.mine_waiting ? `${t.mine_waiting.toLocaleString()} waiting` : null].filter(Boolean).join(' · ');
}

/** Soulseek's line: what is found and what is fetched, from its items; its wanted, the server's count of those not yet
 *  placed (0.19.8). */
export function soulseekLine(v: { wanted: number; items: readonly { state: SoulseekState }[] }): string {
  const found = v.items.filter((i) => i.state === 'found').length;
  const going = v.items.filter((i) => i.state === 'approved' || i.state === 'fetching' || i.state === 'checking').length;
  return [found ? `${found} found` : null, going ? `${going} fetching` : null, `${v.wanted.toLocaleString()} wanted`].filter(Boolean).join(' · ');
}

/** A list with its older page under it (0.19.8: asked by the last one shown, so a request come in meanwhile neither
 *  skips one nor shows one twice), each once; an empty page is its end. */
export function withOlder<T extends { id: number }>(list: readonly T[], page: readonly T[]): { list: T[]; end: boolean } {
  const had = new Set(list.map((r) => r.id));
  return { list: [...list, ...page.filter((r) => !had.has(r.id))], end: !page.length };
}

/** A list read again (its newest page, `fresh`) with the older pages read before under it (0.19.8): those after the new
 *  page's last one in the server's order, as `had` holds it, none twice. Not by id: an import's own requests or a clock
 *  stepped back put ids out of time order. Its last one not among them: only the new page, the rest read again by
 *  `withOlder` as the list scrolls. */
export function keptUnder<T extends { id: number }>(had: readonly T[], fresh: readonly T[]): T[] {
  const at = fresh.length ? had.findIndex((r) => r.id === fresh[fresh.length - 1].id) : -1;
  return at < 0 ? [...fresh] : withOlder(fresh, had.slice(at + 1)).list;
}

/** Cratarr's answer for one request (Ask Lidarr again's, 0.19.9 fix 15) in the old one's place, in each list that has it. */
export function withAnswer<T extends { id: number }, V extends { mine: T[]; waiting: T[] | null }>(view: V, fresh: T): V {
  const put = (list: T[]) => list.map((r) => (r.id === fresh.id ? fresh : r));
  return { ...view, mine: put(view.mine), waiting: view.waiting && put(view.waiting) };
}
