// A sheet drawn from its server entity (SCENARIOS-DC1b TK2, TK8, TK12, TK14, PK1, CT1, CT7; P/DC1b-2-REPORT.md): the track's, a
// line's, the playlist's and the crate's entities answer the actions `decide()` allows for this viewer from this place, each with
// its words, its address and its `away` mark, and the links it goes to. The page draws an entry of its table (lib/menuTable) only
// where the entity sends one of its names, in the server's words; away, only what the server marked `away` (TK12: no right and no
// away set of the page's own). Pure, so the tests take it.
import type { ActionView } from './generated/ActionView';
import type { LinkView } from './generated/LinkView';
import type { EntryId } from './menuTable';

/** What a sheet reads of its entity: its actions and its links. */
export type Sent = { actions: readonly ActionView[]; links: readonly LinkView[] };
export type Offer = ActionView | LinkView;

/** Each entry of the page's table and the server's names that draw it (shared/entries.json's). */
export const SERVER_NAMES: Partial<Record<EntryId, readonly string[]>> = {
  view: ['view'],
  goAlbum: ['go_record'],
  goArtist: ['go_artist'],
  goGenre: ['go_genre'],
  soundsLike: ['sounds_like'],
  otherVersions: ['other_versions'],
  favourite: ['favourite'],
  rating: ['rating'],
  excludeEverywhere: ['exclude_everywhere'],
  excludeArtist: ['exclude_artist_everywhere'],
  notInCrate: ['not_in_crate'],
  addToPlaylist: ['add_to_playlist'],
  pin: ['pin'],
  copyToMine: ['copy_to_mine'],
  saveAsPlaylist: ['save_as_playlist'],
  startCrate: ['start_crate'],
  grabCrate: ['grab_crate'],
  download: ['download'],
  keep: ['sync'],
  share: ['share'],
  sharedWithUsers: ['shared_with_users'],
  info: ['info'],
  webSearch: ['web_search'],
  geniusSearch: ['genius_search'],
  rename: ['rename'],
  renameWord: ['rename_word'],
  mergeWord: ['merge_word'],
  spokenAs: ['spoken_as'],
  edit: ['edit'],
  changeCover: ['change_cover'],
  betterCopy: ['find_better_copy'],
  repair: ['repair'],
  sync: ['sync_links'],
  removeFromList: ['remove_from_list', 'exclude_from_crate'],
  removeWord: ['remove_from_record'],
  deletePlaylist: ['delete'],
  deleteCrate: ['delete'],
};

/** The entity's offers that draw entry `e`, in the order sent: none where it sends none of its names. */
export function offered(s: Sent | null, e: EntryId): Offer[] {
  const names = SERVER_NAMES[e];
  if (!s || !names) return [];
  return [...s.actions, ...s.links].filter((x) => names.includes(x.name));
}

/** The entity's offer named `name`, where it sends one. */
export const sends = (s: Sent | null, name: string): Offer | null => (s ? ([...s.actions, ...s.links].find((x) => x.name === name) ?? null) : null);

/** Whether entry `e` is offered with Cratarr away (TK12): one of its offers the server marked `away`. */
export const awayOffered = (s: Sent | null, e: EntryId): boolean => offered(s, e).some((x) => x.away);

/** A playlist's sheet's item from its entity (PK1): its name, owner, count and sharing as the server says them, never a stand-in. */
export function playlistItem(e: { id: string; properties: { name: string; owner: string; count: number; shared: boolean; mine: boolean } }) {
  const p = e.properties;
  return { id: e.id, name: p.name, count: p.count, dead: 0, owner: p.owner, shared: p.shared, mine: p.mine };
}

/** Where a track's sheet opens from (TK2's `from`) and the list it is opened in (`in`). */
export type TrackPlace = { from: 'library' | 'playlist' | 'crate' | 'search' | 'home' | 'player' | 'work' | 'downloads' | 'several'; in?: string | null };

/** The track route's query for a place. */
export function trackQuery(p: TrackPlace): string {
  const q = new URLSearchParams({ from: p.from });
  if (p.in) q.set('in', p.in);
  return q.toString();
}

/** Whether a track's sheet asks Cratarr at all (DOMAIN-CORE §14): Cratarr's own tracks; never the device's own music, another server's
 *  mode (`isServer`) or a Bandcamp preview, whose sheets the page draws as today. */
export const asksServer = (source: string, isServer: (s: string) => boolean): boolean => source === 'cratarr' && !isServer(source);

/** How a track's Favourite is drawn: known, waiting in its place (disabled) while it is read, or not there (none to have). */
export const heartEntry = (favorite: boolean | null | undefined, unread: boolean): 'known' | 'waiting' | null => (typeof favorite === 'boolean' ? 'known' : unread ? 'waiting' : null);

/** What a link's address opens: a record, an artist by id, a crate (a word's included), a playlist, or a page outside. */
export type Opens = { kind: 'album' | 'artist'; source: string; id: string } | { kind: 'crate' | 'playlist'; id: string } | { kind: 'outside'; url: string } | null;
export function opensOf(href: string): Opens {
  if (/^https?:\/\//.test(href)) return { kind: 'outside', url: href };
  const m = /^(album|artist):([^/]+)\/(.+)$/.exec(href);
  if (m) return { kind: m[1] as 'album' | 'artist', source: m[2], id: m[3] };
  if (href.startsWith('crate:')) return { kind: 'crate', id: href.slice('crate:'.length) };
  if (href.startsWith('playlist:')) return { kind: 'playlist', id: href.slice('playlist:'.length) };
  return null;
}
