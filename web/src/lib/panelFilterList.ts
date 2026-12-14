// The list a panel's Filter works on (0.19.2, the owner 2026-12-07: "A panel's filter always works on the panel, a page's on the
// page"): one rule for every panel with a list, the list as the server's filter knows it (lib/api FilterList), or none where the
// panel's list has no filter of its own.
import type { FilterList } from './generated/FilterList';

/** What a panel shows, as far as its filter goes. */
export type PanelShows = {
  /** A crate looked at as it is (not being made or edited), with its toggles as given. */
  crate: { id: string; favourites?: Extract<FilterList, { kind: 'crate' }>['favourites']; favourite_albums?: Extract<FilterList, { kind: 'crate' }>['favourite_albums'] } | null;
  /** A record's tracks: a record's panel has no funnel of its own (the owner, 2026-10-24, kept 2026-12-10). */
  album: boolean;
  /** An artist's page. */
  artist: { source: string; name: string } | null;
  /** One playlist's tracks. */
  playlist: { id: string } | null;
  /** Several lists at once (a selection): no one list to filter. */
  multi: boolean;
  /** The source the page is on, for a playlist's and a crate's rows. */
  source?: string;
};

/** The list the panel's Filter works on, or none. */
export function panelFilterList(s: PanelShows): { list: FilterList; source?: string } | null {
  if (s.multi) return null;
  if (s.crate) return { list: { kind: 'crate', id: s.crate.id, favourites: s.crate.favourites, favourite_albums: s.crate.favourite_albums }, source: s.source };
  if (s.album || s.artist) return null;
  return s.playlist ? { list: { kind: 'playlist', id: s.playlist.id }, source: s.source } : null;
}
