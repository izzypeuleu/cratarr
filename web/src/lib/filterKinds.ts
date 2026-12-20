// What a Filter sheet offers for a kind of list (0.19.2, the Filter's North Star (2), the owner 2026-12-07: only what that list's
// items can answer, never a condition that does nothing), and whose filter it is: a page's, remembered, or a panel's, temporary
// (lib/listFilter). One rule, read by the sheet (lib/FilterSheet) and the lists.
import type { Axis } from './generated/Axis';
import type { FilterList } from './generated/FilterList';
import { SWITCHES, type ListSwitch } from './pageView.svelte';

/** A label's records had, and those not had: a label's panel has a funnel for each (lib/LabelBody). */
export const LABEL_HAD = 'label:had';
export const LABEL_NOT_HAD = 'label:not_had';
/** An artist's records, those they appear on, and those the library lacks: an artist's panel has a funnel for each (lib/ArtistBody). */
export const ARTIST_RECORDS = 'artist:records';
export const ARTIST_APPEARS = 'artist:appears';
export const ARTIST_MISSING = 'artist:missing';

/** The kinds of list a panel shows: their filter is the panel's, temporary (every open starts with none, kept only in the panel's
 *  history), never remembered per kind. */
const PANEL_KINDS: readonly string[] = ['playlist', 'crate', 'album', 'artist', LABEL_HAD, LABEL_NOT_HAD, ARTIST_RECORDS, ARTIST_APPEARS, ARTIST_MISSING];
export const panelKind = (list: string) => PANEL_KINDS.includes(list);

/** What a sheet offers for `list`: conditions where the server knows its items' facts (Any or All where they hold tracks), the
 *  word for its items, and its switches from the one table. */
export type SheetKind = { conditioned: boolean; items: 'record' | 'playlist' | null; switches: ListSwitch[] };

/** Lists whose items the server knows the facts of: the Library's records, Playlists, a playlist's and a record's tracks, a
 *  label's records (each judged on its own facts and its files', the server's `record_facts`). Crates have none (decision 0060). */
const CONDITIONED = ['library', 'playlists', 'playlist', 'album', LABEL_HAD, LABEL_NOT_HAD, ARTIST_RECORDS, ARTIST_APPEARS, ARTIST_MISSING];
/** Lists of records: their items counted as records. */
const RECORDS = ['library', LABEL_HAD, LABEL_NOT_HAD, ARTIST_RECORDS, ARTIST_APPEARS, ARTIST_MISSING];

export function sheetOf(list: string): SheetKind {
  return {
    conditioned: CONDITIONED.includes(list),
    items: RECORDS.includes(list) ? 'record' : list === 'playlists' ? 'playlist' : null,
    switches: SWITCHES[list] ?? [],
  };
}

/** The axes a list's sheet offers, of those its answer gives (the server's, lib/api filterList): only those some item of the list
 *  can answer (`known`, how many have a value on it), so no condition is offered that does nothing (a label's records not had have
 *  no files: no tempo, key or quality). An axis a condition is already on (`used`) stays, its card still drawn. */
export function answerable<A extends Pick<Axis, 'key' | 'known'>>(axes: readonly A[], used: readonly string[]): A[] {
  return axes.filter((a) => a.known > 0 || used.includes(a.key));
}

/** Whether a list is asked with the libraries switched off (`without`): the Library's. An artist's records are every
 *  library's: their page ignores the switch (0.19.7, the owner, 2026-12-18). */
export const withoutSent = (list: Pick<FilterList, 'kind'>) => list.kind === 'library';
