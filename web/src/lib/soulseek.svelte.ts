// Soulseek in Cratarr (decision 0099 and its amendment; the owner, 2026-11-03: on the Requests page, a fetcher beside
// Lidarr, never reading Lidarr's Wanted): the requests approved in Cratarr, as it searches and fetches them, read while the list shows (often while a search or a fetch is under way), and the
// administrator's calls on them. Administrators' only, as the server's routes are.
import { approveSoulseek, dropSoulseekItem, getSoulseek, soulseekNow, soulseekTrack } from './api';
import type { SoulseekView } from './soulseekRules';
import { toast } from './toast.svelte';
import { errorWords } from './said';

export const soulseek = $state({ view: null as SoulseekView | null, error: null as string | null });

const took = (v: SoulseekView) => ((soulseek.view = v), (soulseek.error = null));

export function loadSoulseek() {
  return getSoulseek().then(took, (e) => (soulseek.error = errorWords(e, "Soulseek's state couldn't be read.")));
}
/** The ticked found records fetched, each from its picked folder (else the best). */
export const fetchFound = (items: { id: string; folder?: number }[]) => approveSoulseek(items).then(took, (e) => toast.fail(e, "They weren't fetched"));
/** Searched now, whatever its wait. */
export const searchSoulseekNow = (id: string) => soulseekNow(id).then(took, (e) => toast.fail(e, "It isn't being searched"));
/** A refused track taken by hand (SKR3.3). */
export const takeSoulseekTrack = (id: string, disc: number, position: number) => soulseekTrack(id, disc, position, 'take').then(took, (e) => toast.fail(e, "It wasn't taken"));
/** A refused track's copy let go, another looked for (SKR3.7). */
export const letGoSoulseekTrack = (id: string, disc: number, position: number) => soulseekTrack(id, disc, position, 'letgo').then(took, (e) => toast.fail(e, "It wasn't let go"));
/** Out of the list. */
export const dropSoulseek = (id: string) => dropSoulseekItem(id).then(took, (e) => toast.fail(e, "It wasn't taken out"));
