// What the page shown now hands the pill's sheets (lib/ContentControls, decided 2026-10-15): a page's view settings (order,
// layout, size) live in the View sheet (lib/ViewSheet) and its own filters in the Filter sheet (lib/FilterSheet), not
// on the page. The page measures its grid and keeps its list as these say; the sheets read and change them (most are
// prefs, remembered by the browser).
import { pageQueries, type Chip } from './quickCrate';
import { bestMatchLabel, ownOrderOf, ranksAlike } from './crateRecords';
import { keepWhile, type Kept } from './keepWhile.svelte';
import { matches } from './search';
import { isLossless } from './copiesRule';
import { orderKeysReading, ordersOf, placeOrdersOf, placeOwnOrder, switchRowsOf, type OrderField } from './lists';
import { untrack } from 'svelte';
import type { IconName } from './Icon.svelte';
import type { AlbumLayout, PanelKind } from './prefs.svelte';
import type { ArtistOrderKey } from './generated/ArtistOrderKey';
import type { CrateOrderKey } from './generated/CrateOrderKey';
import type { RecordOrderKey } from './generated/RecordOrderKey';

// A list's order fields, the one table's (lib/lists: pure, for the tests).
export { ordersOf, type OrderField };

/** The page's own button at the pill's end: a + where it makes something, or with things ticked their menu (⋮). */
/** `progress`: a ring around the icon, 0 to 1, while work goes on (the Downloads page's sync, decision 0038). */
/** The page's own button in its pill. `progress` (0 to 1; null while nothing runs): work it starts and shows, ringed on
 *  the button and unfolded in the pill after a tap (lib/ContentControls); `line`: what that work is at, said there,
 *  also once it ended; `level`: its bar then (0 to 1; full where none). */
export type PageAction = {
  icon: IconName;
  label: string;
  run: () => void;
  progress?: number | null;
  line?: string | null;
  level?: number | null;
  /** Something new behind it, a dot on its corner (Settings' About: What's New not seen, UC03). */
  dot?: boolean;
};
/** A page's mode, a button that stays lit while on, left of its own button (Playlists' Quick add, 0.9.18). */
export type PageMode = { icon: IconName; label: string; on: boolean; toggle: () => void };

/** A playlist chip's least width per size step (prefs.zoom). */
export const PLAYLIST_WIDTHS: readonly number[] = [110, 140, 170, 210, 260, 340];
/** A menu's playlists' least width per size step (Add to playlist, lib/PlaylistToggles): on a phone one column or two,
 *  never three (the owner: a toggle card narrower than that cannot show its name); three on a wider sheet. */
export const LIST_WIDTHS: readonly number[] = [160, 220, 340];

/** An album's least width per size step (prefs.albumZoom): rows need room for their lines, covers less. A table has one
 *  album a line, and no size steps (decision 0042). */
export const ALBUM_WIDTHS: Record<AlbumLayout, readonly number[]> = {
  rows: [240, 280, 340, 420, 520, 680],
  grid: [110, 140, 170, 210, 260, 340],
  table: [],
  // Flow sizes itself from the room it has (lib/CoverFlow).
  flow: [],
};

export const ALBUM_LAYOUTS = [
  { value: 'rows' as const, label: 'Rows', icon: 'list' as const },
  { value: 'grid' as const, label: 'Covers', icon: 'layoutGrid' as const },
  { value: 'table' as const, label: 'Table', icon: 'table' as const },
  // Digging through the albums (the owner, 2026-10-23): a coverflow, lib/CoverFlow.
  { value: 'flow' as const, label: 'Flow', icon: 'albums' as const },
];

// Each order ascending as named (A–Z, oldest first, fewest first); a list's arrow turns it round. Those the table says start down
// (Plays, Last played, Rating, Quality, Tracks, Length) start the other way round: most first. The one table's (LK1).
export const ALBUM_ORDERS: OrderField<RecordOrderKey>[] = ordersOf('record');
/** Classical's composers (lib/ComposerList): an artist list's orders, their name and how many records. */
export const COMPOSER_ORDERS: OrderField<ArtistOrderKey>[] = ordersOf('artist');
/** The orders by how you used the albums (lib/albums albumUses): read when chosen. */
export const USE_ORDERS = orderKeysReading<RecordOrderKey>('record', 'use');
export { isLossless };
/** An album's quality, to order by: lossless above lossy, then its lowest bit rate (decision 0060). */
export const qualityOf = (a: { format: string | null; bitrate_kbps: number | null }) =>
  (isLossless(a.format, a.bitrate_kbps) ? 100_000 : 0) + (a.bitrate_kbps ?? 0);

/** The Playlists page's layouts: its chips, or a table (decision 0042). */
export const PLAYLIST_LAYOUTS = [
  { value: 'chips' as const, label: 'Chips', icon: 'layoutGrid' as const },
  { value: 'table' as const, label: 'Table', icon: 'table' as const },
];

// The playlists' orders and their order (lib/playlistOrder, pure for the tests).
export { LIST_ORDERS, PLAYLIST_ORDERS, playlistBy } from './playlistOrder';

/** The crates' orders: the Crates page's own first (As made), then a crate list's. */
export const CRATE_ORDERS: OrderField<CrateOrderKey>[] = placeOrdersOf<CrateOrderKey>('crates');

/** A list of tracks' fields (decision 0060): every list of tracks offers all its rows know. Its own order is named by
 *  what it is: Playlist order, Track number (an album), Newest album first (an artist); a crate's where it has one
 *  (lib/crateRecords ownOrderOf), after Best match, which a crate opens on (decision 0094, amended). Best match on every
 *  list of Cratarr's own (`taste`; decision 0094 #3): a crate's first, the others' after their own order. */
import type { TrackOrderKey } from './generated/TrackOrderKey';
export type { TrackOrderKey };
export function trackOrders(kind: PanelKind, crate?: string | null, taste = true, alike = ranksAlike(crate)): OrderField<TrackOrderKey>[] {
  const placeOf: Partial<Record<PanelKind, string>> = { playlist: 'playlist', album: 'album', artist: 'artist_tracks' };
  const own = kind === 'crate' ? ownOrderOf(crate) : (placeOf[kind] ? (placeOwnOrder(placeOf[kind]!)?.word ?? null) : null);
  return [
    ...(kind === 'crate' ? [{ value: 'bestMatch' as const, label: bestMatchLabel(alike) }] : []),
    ...(own ? [{ value: 'own' as const, label: own }] : []),
    ...(kind !== 'crate' && taste ? [{ value: 'bestMatch' as const, label: 'Best match' }] : []),
    // A list of tracks' orders, the one table's (LK1): an album's own tracks need no Album or Track number.
    ...ordersOf<TrackOrderKey>('track').filter((o) => kind !== 'album' || (o.value !== 'album' && o.value !== 'track')),
  ];
}

/** Each kind of list's own switches in the Filter sheet, after the conditions (decisions 0060 and 0061). A kind of list
 *  is a page's id or a panel kind. `incoming`: only where a library is used as Incoming. */
/** A list's switch in its filter. `invert`: shown on while the key is not kept (a source to include, the key keeping it
 *  left out), so what is left out counts as the filter on. */
export type ListSwitch = { key: string; label: string; incoming?: true; invert?: true; section?: string };
/** A kind's switches as the one table declares them (lib/lists, LK1); `device` false: without those only the device answers. */
export const switchesOf = (kind: string, device = true): ListSwitch[] =>
  switchRowsOf(kind, device).map((w) => ({ key: w.key, label: w.word, ...(w.invert ? { invert: true as const } : {}), ...(w.section ? { section: w.section } : {}) }));
/** A playlist's tracks: the track kind's, but Available offline, which the page answers on the Library alone. */
const TRACK_SWITCHES: ListSwitch[] = switchesOf('track', false);
/** The switch only this device can answer: what it holds is no word of Cratarr's (lib/listFilter). */
export const HERE = 'here';
export const SWITCHES: Record<string, ListSwitch[]> = {
  // Not Lossless only, Upgrades waiting or Duplicates waiting (the owner, 2026-10-24: not filter options).
  library: switchesOf('record'),
  playlists: switchesOf('playlist'),
  // In the panel, every list's own (0.19.2, the owner 2026-12-07; 2026-10-24's "a playlist's only" ended): a list of tracks', a
  // label's records' (the record kind's, Available offline not: what the device holds is the Library's).
  playlist: TRACK_SWITCHES,
  album: TRACK_SWITCHES,
  'label:had': switchesOf('record', false),
  'label:not_had': switchesOf('record', false),
  'artist:records': switchesOf('record', false),
  'artist:appears': switchesOf('record', false),
  'artist:missing': switchesOf('record', false),
  // The Library's Spotify lists (decision 0073; the owner, 2026-10-27): everything shows, marked; what to leave out.
  spotify: switchesOf('spotify'),
  // The built-in crates (Home's and Unlisted, 0.9.3) hidden on asking (the owner, 2026-10-25).
  crates: switchesOf('crate'),
  // Discover (the owner, 2026-10-24): its sources, each on unless left out; and the artists to leave out.
  discover: switchesOf('discover'),
};

/** View's Dates, on the album lists: how long ago, or the date. */
export const DATES = [
  { value: true, label: 'Relative' },
  { value: false, label: 'Absolute' },
];

export const DIRECTIONS = [
  { value: false, label: 'Ascending', icon: 'arrowUp' as const },
  { value: true, label: 'Descending', icon: 'arrowDown' as const },
];

export const pageView = $state({
  /** The page's grid width, which its size steps depend on (lib/SizeControl). */
  width: 0,
  /** The page's search (the pill's field): what its list is filtered by; empty again on another page. */
  query: '',
  /** A library of the page's list is switched off (lib/AlbumShelf): the pill's funnel is lit. */
  narrowed: false,
  /** How many of the page's list its filter lets through, of how many (the Filter sheet's count); null: not counted.
   *  `pending`: the server's answer to a changed filter is on its way (the count is the last one's). */
  counted: null as { shown: number; total: number; pending?: boolean } | null,
  /** The pill's search field is open (App's title gives way when it leaves no room, lib/ContentControls). */
  searchOpen: false,
  /** The page's own button at the pill's end (usePageAction), while it shows. */
  action: null as PageAction | null,
  /** The page's mode button (usePageMode), while it shows. */
  mode: null as PageMode | null,
  /** The page's words leaving none of its list: what comes back without them ("101 records without", searchNone). */
  none: null as string | null,
  /** The panel's, the same ("12 tracks without"), while the page's search leaves none of what it holds. */
  panelNone: null as string | null,
  /** A control page's panel shows what the words find in its siblings (Settings' parts, Health's problems, Insights'
   *  views): its own none is not said then, the siblings are the answer (searchElsewhere). */
  elsewhere: false,
});

/** What a list's words leave none of: how many come back without them, one and many of its kind. */
export type Without = { n: number; one: string; many?: string };
/** The calling page's own search finding none (0.13; the owner, 2026-10-31: A2, "an overlay pointing at the search
 *  glass with a button to clear"): how many of what it lists come back `without` the words, while they leave none of
 *  it, else null. Said as every cause is (decision 0095, the owner 2026-11-02: "Count without cause", "101 records
 *  without [Search ✕]"), from the lit magnifier (lib/ContentControls); the list itself says nothing then. A panel the
 *  same (`where` 'panel', the owner 2026-11-02: an artist's panel said "Nothing of Lawrence Guy's matches." with nothing
 *  pointing at the words that did it), by whichever pill holds the search (the page's beside it, its own over the
 *  page). An effect: it follows what `without` reads. */
export function searchNone(without: () => Without | null | false | 0 | undefined, where: 'page' | 'panel' = 'page') {
  const key = where === 'page' ? 'none' : 'panelNone';
  $effect(() => {
    const w = pageView.query.trim() ? without() : null;
    const mine = w && w.n > 0 ? `${howMany(w.n, w.one, w.many)} without` : null;
    pageView[key] = mine;
    // Gone with the page (or the panel's view), unless the next has said its own already.
    return () => {
      if (untrack(() => pageView[key]) === mine) pageView[key] = null;
    };
  });
}

/** What hides part of a list (the owner, 2026-11-02, on a proposal: "33 of 36 tracks hidden by [Search ✕]
 *  [Favourites only ✕]"; a long-press on the lit magnifier or funnel shows it): its line and each cause that keeps one
 *  out, as 0095's popover says nothing. Asked only then (the filter's explain is a request). */
export type Hidden = { said: string; chips: { label: string; onclear?: () => void; onopen?: () => void }[] };
const hiddenAsks: Record<'page' | 'panel', (() => Promise<Hidden | null>) | null> = { page: null, panel: null };
/** The calling list's answer to "what hides part of it", the page's or a panel's (an effect: while it shows). */
export function explainHidden(ask: () => Promise<Hidden | null>, where: 'page' | 'panel' = 'page') {
  $effect(() => {
    hiddenAsks[where] = ask;
    return () => {
      if (hiddenAsks[where] === ask) hiddenAsks[where] = null;
    };
  });
}
/** What hides part of the page's list, or the panel's; null where nothing does or none says. */
export const askHidden = (where: 'page' | 'panel') => hiddenAsks[where]?.().catch(() => null) ?? Promise.resolve(null);

/** A control page's panel finding the words in its siblings (an effect: it follows what `found` reads). */
export function searchElsewhere(found: () => boolean) {
  $effect(() => {
    const mine = found();
    pageView.elsewhere = mine;
    return () => {
      if (untrack(() => pageView.elsewhere) === mine) pageView.elsewhere = false;
    };
  });
}

/** Gives the pill's last button to the calling page while it shows (an effect: it follows what `get` reads). */
export function usePageAction(get: () => PageAction | null) {
  $effect(() => {
    const mine = get();
    pageView.action = mine;
    // Gone with the page, unless the next page has set its own already.
    return () => {
      if (untrack(() => pageView.action?.run) === mine?.run) pageView.action = null;
    };
  });
}

/** Gives the pill a mode button for the calling page while it shows, as usePageAction. */
export function usePageMode(get: () => PageMode | null) {
  $effect(() => {
    const mine = get();
    pageView.mode = mine;
    return () => {
      if (untrack(() => pageView.mode?.toggle) === mine?.toggle) pageView.mode = null;
    };
  });
}

/** The search's matcher in (0.12, lib/matcherLoad): what the pill lets through is read again then. */
const matching = $state({ ready: false });
export const matcherLoaded = () => (matching.ready = true);

/** Whether the pill's search lets these texts through, as every search matches (lib/search; 0.12: the server's
 *  matcher, separators aside, an alias as good as the name, a few typos forgiven). */
export function matchesSearch(...texts: (string | null | undefined)[]): boolean {
  void matching.ready;
  return (listQueries?.value ?? pageQueries(pageView.query, null)).some((q) => matches(q, ...texts));
}
/** The page's search as lines of words, each one way it can match (as matchesSearch reads it): what the server judges
 *  as the search where it says what keeps things out (decision 0095). None: no words. */
export const searchLines = (): string[] => (pageView.query.trim() ? (listQueries?.value ?? pageQueries(pageView.query, null)).map((q) => q.join(' ')).filter(Boolean) : []);
/** Whether the page's list gives its place to the loader: its words read as a crate for longer than the one rule keeps
 *  what it showed (lib/loader). */
export const listReading = () => !!listQueries?.loader;

/** The crate the search's words read as, on a page whose list matches by its terms (App registers it in its setup: the
 *  pages with the crate card, lib/quickCrate crateCardOn), and whether its reading is still on its way; none elsewhere.
 *  While it is (lib/loader, the one rule), the list goes by the words it went by before, then gives way to the loader. */
let listQueries: Kept<string[][]> | null = null;
export function matchCrateBy(crateOfWords: () => { chips: readonly Chip[] | null; pending: boolean } | null) {
  listQueries = keepWhile(
    () => pageQueries(pageView.query, crateOfWords()?.chips ?? null),
    () => !!crateOfWords()?.pending,
    () => pageView.query.trim(),
  );
}

export const searchFor = (page: string) =>
  page === 'playlists'
    ? 'Filter playlists'
    : page === 'library' || page === 'local-albums'
      ? 'Filter records'
      : page === 'downloads'
        ? 'Filter downloads'
        : page === 'discover'
          ? 'Filter suggestions'
          : page === 'crates'
            ? 'Filter crates'
            : page === 'insights'
              ? 'Search insights'
              : page === 'health'
                ? 'Search health'
                : page === 'requests'
                  ? 'Filter requests'
        : page === 'settings'
          ? 'Search settings'
      : page === 'home'
        ? 'Search everything'
        : null;

/** The pages whose view settings the View sheet holds. */
export const hasView = (page: string) => ['playlists', 'library'].includes(page);

/** How many, in words. */
export const howMany = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;
