// Artists left out (0.10, decision 0083; the owner, 2026-10-30): everywhere (every crate, the fixed ones too, radio,
// Autoplay, Discover), the account's one list; or of one crate ("Not in this crate", an Artist-is-not row of its filter).
// Read when a menu or Settings needs it; each change says so with Undo. A server before 0.10 has neither: nothing shows.
import { backInCrate, excludeArtist, getCrate, getExcludedArtists, includeArtist, notInCrate, type ExcludedArtist, type NotArtist } from './api';
import { artistKey } from './artistCredits';
import { rowOf } from './excludedRows';
import { toast } from './toast.svelte';
import { can } from './capabilities.svelte';
import { withUndo } from './undo.svelte';

export const excludedArtists = $state({
  /** The account's, everywhere; null until read (or a server without them). */
  everywhere: null as ExcludedArtist[] | null,
  /** Each crate's own, by crate id, as read. */
  crates: {} as Record<string, NotArtist[]>,
  /** Goes up when a crate's own change: its panel reads its rows again. */
  version: 0,
});

let asked = false;
/** Read once (again after a change elsewhere); a server without the list leaves it null. */
export function loadExcludedArtists(again = false) {
  if (asked && !again) return;
  // Not asked where the server's list says it has none (0.11, lib/capabilities: exclude_artists); it stays null.
  if (can('exclude_artists') === false) return;
  asked = true;
  getExcludedArtists().then(
    (l) => (excludedArtists.everywhere = l ?? []),
    () => {},
  );
}
export const excludedEverywhere = (name: string, id?: string | null) => !!rowOf(excludedArtists.everywhere, name, id);

/** Out everywhere, or back. */
export async function setExcludedEverywhere(name: string, on: boolean, id?: string | null) {
  const key = artistKey(name);
  try {
    if (on) {
      const { result: r, undo } = await excludeArtist(key, name);
      excludedArtists.everywhere = [...(excludedArtists.everywhere ?? []).filter((a) => a.key !== r.key), { key: r.key, name: r.name, at: r.at }];
      withUndo(`${name} excluded everywhere.`, [undo], { after: () => loadExcludedArtists(true) });
    } else {
      const was = rowOf(excludedArtists.everywhere, name, id);
      const { result: r, undo } = await includeArtist(was?.key ?? key);
      excludedArtists.everywhere = (excludedArtists.everywhere ?? []).filter((a) => a.key !== r.key);
      withUndo(`${name} back everywhere.`, [undo], { after: () => loadExcludedArtists(true) });
    }
  } catch (e) {
    toast.fail(e, on ? `Could not exclude ${name}` : `Could not take ${name} back`);
  }
}

/** A crate's own, read when its panel shows (a server before 0.10: none). */
export function loadCrateArtists(crate: string) {
  getCrate(crate).then(
    (c) => (excludedArtists.crates[crate] = c?.not_artists ?? []),
    () => {},
  );
}
export const notInThisCrate = (crate: string | null, name: string, id?: string | null) => !!crate && !!rowOf(excludedArtists.crates[crate], name, id);

/** Out of one crate, or back in it. */
export async function setNotInCrate(crate: string, name: string, on: boolean, id?: string | null) {
  try {
    const was = rowOf(excludedArtists.crates[crate], name, id);
    const key = was?.key ?? artistKey(name);
    // Out of reach the list as it will be (the outbox sends the change when Cratarr answers again, lib/later).
    const rest = (excludedArtists.crates[crate] ?? []).filter((a) => a.key !== key);
    const meanwhile = () => ({ crate, not_artists: on ? [...rest, { key, name }] : rest, undo: null });
    const r = on ? await notInCrate(crate, name, meanwhile) : await backInCrate(crate, key, meanwhile);
    excludedArtists.crates[crate] = r.not_artists;
    excludedArtists.version++;
    withUndo(on ? `${name} out of this crate.` : `${name} back in this crate.`, [r.undo], { after: () => (loadCrateArtists(crate), excludedArtists.version++) });
  } catch (e) {
    toast.fail(e, on ? `Could not leave ${name} out` : `Could not take ${name} back`);
  }
}
