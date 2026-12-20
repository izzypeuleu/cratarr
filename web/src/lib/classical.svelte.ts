// The Library's Classical (0.10; the owner, 2026-10-30): chosen as its kind, it opens on its composers (GET
// /api/classical/composers), a record under each of its composers; a composer opens their records, the Library's own
// list narrowed to them. The composer rides in the address (`#/library?composer=<key>`, kept as the panel opens over
// it, lib/panel), so back returns to the composers as any step does.
import { hiddenLibraries } from './listFilter.svelte';
import { getClassicalComposer, getClassicalComposers } from './api';
import { hereWith, wordHere } from './addresses';
import { CLASSICAL } from './recordTypeRules';
import { classicalListed, typeNow } from './recordTypes.svelte';
import { byComposer, type Composer } from './composers';
import { errorWords } from './said';

export const classical = $state({
  composers: null as Composer[] | null,
  error: null as string | null,
  /** The composer whose records show, and those records' album ids. */
  composer: null as { key: string; name: string; records: Set<string> } | null,
});

/** Whether the Library shows the composers now (Classical chosen, no composer open): its View is theirs. */
export const composersShown = () => typeNow() === CLASSICAL && classicalListed() && !classical.composer;

let asked: string | null = null;
/** The composers, read once for the libraries switched on (again with `fresh`, or when those change). */
export function loadComposers(fresh = false) {
  const without = hiddenLibraries();
  const key = JSON.stringify(without ?? []);
  if (asked === key && !fresh) return;
  asked = key;
  getClassicalComposers(without).then(
    (l) => ((classical.composers = [...(l ?? [])].sort(byComposer)), (classical.error = null)),
    (e) => (classical.error = errorWords(e, "The composers couldn't be read.")),
  );
}

/** The composer the address names, if any. */
export const composerInAddress = () => wordHere('composer');

/** A composer opened: a step of its own in the address. */
export function openComposer(c: Composer) {
  location.hash = hereWith((w) => w.set('composer', c.key));
}

let shownKey: string | null = null;
/** The composer's records for the address's composer (none: the list of composers). */
export function followAddress() {
  const key = composerInAddress();
  if (key === shownKey) return;
  shownKey = key;
  if (!key) return void (classical.composer = null);
  const known = classical.composers?.find((c) => c.key === key);
  getClassicalComposer(key).then(
    (c) => shownKey === key && (classical.composer = { key, name: c.name || known?.name || '', records: new Set(c.records) }),
    (e) => shownKey === key && (classical.error = errorWords(e, "The composer couldn't be read.")),
  );
}
if (typeof window !== 'undefined') addEventListener('hashchange', followAddress);
