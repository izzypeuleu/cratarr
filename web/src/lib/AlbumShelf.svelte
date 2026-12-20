<script lang="ts">
  // An album list (Incoming, Collection), filtered by the pill's search: each server's albums in columns as the playlist chips are,
  // in the order, layout and size chosen in the pill's View (lib/ViewSheet, decided 2026-10-15). Rows are extra large rows (Row),
  // the grid is tiles (Tile), the table one album a line with its columns where there is room (decision 0042). A tap views the album in the panel, its cover's play icon plays it, a row's ⋮ opens its
  // menu (lib/AlbumMenu, the page's: `onmenu`). Select (decided 2026-10-16, as the panel's track lists and
  // Playlists): the list header's icon or a long-press ticks albums, a tap then ticks too, and the select bar
  // (lib/SelectBar) plays, puts next, queues, favours or downloads the ticked ones, one album after another, or opens
  // the menu of one (a tile's menu is this way); several, their menu with what one album's has (lib/SeveralAlbums).
  import ChoiceMark from './ChoiceMark.svelte';
  import { hiddenLibraries } from './listFilter.svelte';
  import CoverPlay from './CoverPlay.svelte';
  import CoverWait from './CoverWait.svelte';
  import { NearBlocks } from './nearBlocks.svelte';
  import { nearFor } from './reveal';
  import { panelBeside } from './glass.svelte';
  import { untrack, type Snippet } from 'svelte';
  import { fromAction } from 'svelte/attachments';
  import { albumCoverUrl, search, setAlbumFavorite, type ListBlocked, type ListedAlbum, type ShelfSource } from './api';
  import { answers, pointAt, type Answer } from './attribution';
  import { lastOf } from './lastChange.svelte';
  import { causeChip, filterOf } from './listFilter.svelte';
  import NothingPopover from './NothingPopover.svelte';
  import ExcludedSheet from './ExcludedSheet.svelte';
  import { askIfMany, fewAtATime } from './many.svelte';
  import { plural } from './insights.svelte';
  import { recordByline } from './recordByline';
  import { recordsWord } from './recordTypeRules';
  import { listShows, matchLine, nameRank, shelfWords, words, type Matched } from './search';
  import { bestFirst } from './bestMatch';
  import { placeSearchedOrder } from './lists';
  import { keepWhile } from './keepWhile.svelte';
  import Asking from './Asking.svelte';
  import Notice from './Notice.svelte';
  import Cover from './Cover.svelte';
  import FlowStage from './FlowStage.svelte';
  import { albumAway } from './away.svelte';
  import { libraryLayoutShown } from './layouts';
  import ViewSheet from './ViewSheet.svelte';
  import { addedOn, albumPlay, loadAlbumUses, playAlbums, playListedAlbum, quality, tracksOfAlbums, useOf, weak } from './albums.svelte';
  import { download, inApp } from './app.svelte';
  import { isFavorite, loadAlbumFavorites, setFavorite } from './favourites.svelte';
  import SelectBar from './SelectBar.svelte';
  import { toast } from './toast.svelte';
  import SelectionMenu from './SelectionMenu.svelte';
  import SeveralAlbums, { type Ask } from './SeveralAlbums.svelte';
  import RecordEdit from './RecordEdit.svelte';
  import ConfirmSheet from './settings/ConfirmSheet.svelte';
  import { playCollection } from './play.svelte';
  import { DEVICE } from './deviceMusic.svelte';
  import type { LocalTrack } from './localPlayer.svelte';
  import Icon from './Icon.svelte';
  import { longpress } from './longpress';
  import SelectSheet from './SelectSheet.svelte';
  import { albumSubject, opening, pageCovered, panel, viewFound, viewPlaylist } from './panel.svelte';
  import { leaveSearch } from './globalSearch.svelte';
  import { prefs, type AlbumLayout } from './prefs.svelte';
  import type { RecordOrderKey } from './generated/RecordOrderKey';
  import CardChip from './CardChip.svelte';
  import { cardOf, drawn, type CardLayout, type CoverZones, type Spot } from './cardLayout';
  import { clockText } from './remote.svelte';
  import { playing as nowPlaying } from './remote.svelte';
  import Row from './Row.svelte';
  import ListHead from './ListHead.svelte';
  import { matchesSearch, ALBUM_ORDERS, ALBUM_WIDTHS, howMany, pageView, qualityOf, searchNone, USE_ORDERS, explainHidden } from './pageView.svelte';
  import { dotsOf, heardAs, recordOn } from './copiesRule';
  import { libraryShown, shownIn } from './sources.svelte';
  import Tile from './Tile.svelte';
  import type { Cell } from './Row.svelte';
  import { headCells as headCellsOf, headSort, type Order } from './columnHead';
  import { columnOrder, fit } from './columns.svelte';
  import { errorWords } from './said';
  import { shownLine } from './pageLog';

  let {
    sources,
    empty,
    order = $bindable(),
    down = $bindable(false),
    extra,
    onmenu,
    onplay,
    actions,
    countMore,
    unfiltered = null,
    explain = null,
    kind = 'library',
    place,
  }: {
    sources: ShelfSource[];
    /** Said for a server without albums. */
    empty: string;
    /** The order the viewer chose (the list's header, or View), and turned round. */
    order: RecordOrderKey;
    down?: boolean;
    /** More lines about an album, the page's own (Incoming: its conversion, how it relates to Music). */
    extra?: Snippet<[ShelfSource, ListedAlbum]>;
    /** An album's menu (lib/AlbumMenu, the page's), from its ⋮ or the select bar's More. */
    onmenu: (source: ShelfSource, a: ListedAlbum, anchor: DOMRect) => void;
    /** A cover's Play, the page's own (Downloads: from the device); else the album plays as the Library's do. */
    onplay?: (source: ShelfSource, a: ListedAlbum) => void;
    /** The select bar's buttons, the page's own: the ticked albums, and the end of selecting. */
    actions?: Snippet<[{ s: ShelfSource; a: ListedAlbum }[], () => void]>;
    /** After the list header's count ("12 records · 1.2 GB"). */
    countMore?: string;
    /** What it holds before the page's filter, and what keeps each out by it (the filter's answer with `explain`):
     *  where it shows none, why, truly (decision 0095; the owner, 2026-11-02: "the real true attribution"), its
     *  search one of the causes. */
    unfiltered?: ShelfSource[] | null;
    explain?: (() => Promise<ListBlocked | null>) | null;
    /** Its kind of list (the filter's), for the causes' chips. */
    kind?: string;
    /** Its place in the lists (lists.json): the Library's offers Best match while words are typed (0.19.8). */
    place?: string;
  } = $props();
  const playOf = (s: ShelfSource, a: ListedAlbum) => (onplay ? onplay(s, a) : playListedAlbum(s.id, a));

  let width = $state(0);
  // View's size steps depend on the width the lists have.
  $effect(() => {
    pageView.width = width;
  });

  // Only what is near is made (lib/nearBlocks). Each server's albums are cut into blocks of whole grid rows, each its
  // own grid, so the columns line up from block to block.
  /** As chosen in View, as it can be here (lib/layouts: no table on a phone's screen); the table while the page's
   *  search has words, a phone's too. */
  const layout = $derived(libraryLayoutShown('albums'));
  /** The row's or the tile's card as placed by hand (APP-2, the View sheet's editor at Advanced), else today's. */
  const cardLayout = $derived<CardLayout>(layout === 'grid' ? 'grid' : 'rows');
  const card = $derived(cardOf(prefs.albumCards[cardLayout], cardLayout));
  /** A tile's dots: beside its title where its card has them. */
  const tileDots = (s: ShelfSource, a: ListedAlbum) => (card.title.includes('dots') ? dotsIn(s, a) : []);
  const table = $derived(layout === 'table');
  // A table's lines touch, as a table's do.
  const GAP = $derived(table ? 0 : 10);
  const ROWS_PER_BLOCK = 8;
  const minPx = $derived(table ? width : ALBUM_WIDTHS[layout][prefs.albumZoom]);
  const cols = $derived(table ? 1 : Math.max(1, Math.floor((width + GAP) / (minPx + GAP))));
  const perBlock = $derived(cols * ROWS_PER_BLOCK);
  const dotsIn = (s: ShelfSource, a: ListedAlbum) => dotsOf(a, s.library_info, shownIn(s.id));
  const blocksOf = (albums: ListedAlbum[]) => {
    const out: ListedAlbum[][] = [];
    for (let i = 0; i < albums.length; i += perBlock) out.push(albums.slice(i, i + perBlock));
    return out;
  };
  const blocks = new NearBlocks();
  $effect(() => () => blocks.dispose());
  // The blocks themselves are made a few at a time (the owner, 2026-11-02: the Library's picker took long before the
  // page responded): a whole Library is hundreds of blocks (a phone's 3,300 records, 412), each a box watched for
  // coming near, and making them all at once held the page for most of a second. The first screens' at once, the rest
  // in short tasks after (the page answering a tap between them), one box as tall as they will be meanwhile, so the
  // page has its length from the start.
  const FIRST_BLOCKS = 12;
  const MORE_BLOCKS = 40;
  let reach = $state(FIRST_BLOCKS);
  /** A grid row's height as the blocks made so far measure it, else a row's usual height (a tile: its column's width
   *  and two lines), for the blocks not made yet. */
  const rowHeight = $derived.by(() => {
    let h = 0;
    let n = 0;
    const tail = `:${perBlock}:${layout}:`;
    for (const [key, height] of Object.entries(blocks.heights)) {
      if (!key.includes(tail) || !blocks.rowsOf[key]) continue;
      h += height - (blocks.rowsOf[key] - 1) * GAP;
      n += blocks.rowsOf[key];
    }
    if (n) return h / n;
    return layout === 'grid' ? (width - GAP * (cols - 1)) / cols + 64 : table ? 64 : 90;
  });
  const estimate = (n: number) => {
    const rows = Math.ceil(n / cols);
    return rows * rowHeight + (rows - 1) * GAP;
  };
  // What is playing (the shell polls it), so the album being listened to stands out.
  const playing = $derived(nowPlaying());

  // As every search reads (lib/search, decision 0072).
  // Deep (decision 0072, 0.9.3): Cratarr's own albums the server finds by one of their tracks, with why; asked a moment
  // after the words stop changing. The rest as every search reads, in the browser.
  let deep = $state<Map<string, Matched>>(new Map());
  /** The words the server has answered for: till then no "none match" (the owner, 2026-10-25: it said so before the
   *  albums found by a track were in). */
  let deepFor = $state('');
  /** The words it failed for, and why: said with Try again, never "No records match." (the owner, 2026-11-02: a failure
   *  is not an answer). */
  let deepFailed = $state<{ q: string; text: string } | null>(null);
  let deepAgain = $state(0);
  $effect(() => {
    const q = pageView.query.trim();
    void deepAgain;
    if (!q) {
      deep = new Map();
      deepFor = '';
      deepFailed = null;
      return;
    }
    let gone = false;
    const t = setTimeout(() => {
      search(q, ['album'], 100, 0, hiddenLibraries()).then(
        (r) => {
          if (gone) return;
          const m = new Map<string, Matched>();
          for (const it of r.groups.album?.items ?? []) {
            const on = it.matched.find((x) => x.on === 'track');
            if (on) m.set(it.subject, on);
          }
          deep = m;
          deepFor = q;
          deepFailed = null;
        },
        (e) => !gone && (deepFailed = { q, text: errorWords(e, 'The search through tracks could not be asked') }),
      );
    }, 250);
    return () => {
      gone = true;
      clearTimeout(t);
    };
  });
  /** Why an album found only by a track is there: the track, and how many of its tracks match. */
  const deepOf = (s: ShelfSource, a: ListedAlbum) => (pageView.query.trim() ? deep.get(albumSubject(s.id, a.id)) : undefined);
  // Whatever its line shows, the words find (`shelfWords`, SCENARIOS-PF PF.5), and the server's hits by a track.
  const matches = (s: ShelfSource, a: ListedAlbum) => matchesSearch(...shelfWords(a)) || !!deepOf(s, a);
  /** Its second line: its artist, then a classical record's performers (lib/recordByline). */
  const byline = (a: ListedAlbum) => recordByline(a);
  // The libraries switched off in the filter leave their albums out; the pill's funnel says so while one is.
  $effect(() => {
    pageView.narrowed = sources.some((s) => (s.libraries ?? []).some((l) => !libraryShown(s.id, l)));
    return () => (pageView.narrowed = false);
  });
  // Artists without a leading "The", numbers in number order, accents and case aside.
  const collator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });
  // Each artist's name as it sorts, made once (a whole Library's sort compares tens of thousands of times).
  const names = new Map<string, string>();
  const name = (s: string | null) => {
    const k = s ?? '';
    let n = names.get(k);
    if (n === undefined) names.set(k, (n = k.replace(/^the\s+/i, '')));
    return n;
  };
  const byArtist = (x: ListedAlbum, y: ListedAlbum) => collator.compare(name(x.artist), name(y.artist)) || (x.year ?? 0) - (y.year ?? 0);
  const byTitle = (x: ListedAlbum, y: ListedAlbum) => collator.compare(x.title, y.title);
  // An order of one server's albums: how you used them (plays, last played, rating) is per server.
  const compareIn = (source: string): Record<RecordOrderKey, (x: ListedAlbum, y: ListedAlbum) => number> => {
    const use = (a: ListedAlbum) => useOf(source, a.id);
    return {
      artist: (x, y) => byArtist(x, y) || byTitle(x, y),
      title: (x, y) => byTitle(x, y) || byArtist(x, y),
      // Ascending as named (oldest first); the header's arrow turns it round.
      year: (x, y) => (x.year ?? -1) - (y.year ?? -1) || byArtist(x, y) || byTitle(x, y),
      added: (x, y) => (x.added ?? 0) - (y.added ?? 0),
      plays: (x, y) => use(x).plays - use(y).plays || (use(x).played ?? 0) - (use(y).played ?? 0),
      played: (x, y) => (use(x).played ?? 0) - (use(y).played ?? 0),
      rating: (x, y) => use(x).rating - use(y).rating || use(x).plays - use(y).plays,
      quality: (x, y) => qualityOf(x) - qualityOf(y) || byArtist(x, y) || byTitle(x, y),
      tracks: (x, y) => x.tracks - y.tracks || byArtist(x, y) || byTitle(x, y),
      // Not known (null) below every known one, whichever way round.
      length: (x, y) => (x.duration_secs ?? -1) - (y.duration_secs ?? -1) || byArtist(x, y) || byTitle(x, y),
      // Best match is the words' (`ranked`, below), never a saved one; were it kept, by artist.
      bestMatch: (x, y) => byArtist(x, y) || byTitle(x, y),
    };
  };
  // Best match (0.19.8; the owner: the Library's records only): while words are typed, the records found in how well their
  // name matches them (lib/bestMatch), the order chosen between equals; another order picked meanwhile holds until the
  // words are cleared, and then the order chosen is back.
  const searched = $derived(place ? placeSearchedOrder<RecordOrderKey>(place) : null);
  let pickedOver = $state(false);
  $effect(() => {
    if (!pageView.query.trim()) pickedOver = false;
  });
  const typed = $derived(searched && !pickedOver ? words(pageView.query) : []);
  const ranked = $derived(typed.length > 0);
  const found = $derived(
    sources.map((s) => {
      const on = shownIn(s.id);
      const cmp = compareIn(s.id)[order];
      const albums = s.albums.filter((a) => recordOn(a, on) && matches(s, a)).map((a) => heardAs(a, s.library_info, on));
      if (ranked) return { s, albums: bestFirst(albums, typed, (a) => nameRank(a.title, typed), down ? (x, y) => cmp(y, x) : cmp) };
      albums.sort(cmp);
      return { s, albums: down ? albums.reverse() : albums };
    }),
  );
  /** The list header's orders and choice: Best match first while it ranks. */
  const headFields = $derived(searched && pageView.query.trim() ? [searched, ...ALBUM_ORDERS] : ALBUM_ORDERS);
  const pickOrder = (key: RecordOrderKey) => {
    pickedOver = !!pageView.query.trim() && key !== 'bestMatch';
    if (key !== 'bestMatch') order = key;
  };
  // Searching, the server's finds not in yet and the browser's own none: the last list stays (the owner, 2026-10-25: the
  // list and its header went and came back with the albums found by a track), then the loader (lib/loader, the one rule).
  const pending = $derived(!!pageView.query.trim() && deepFor !== pageView.query.trim() && deepFailed?.q !== pageView.query.trim());
  const none = (l: typeof found) => l.every((x) => !x.albums.length);
  const kept = keepWhile(() => found, () => pending && none(found), () => pageView.query.trim());
  const shown = $derived(kept.loader ? found : kept.value);
  // The rest of the blocks, MORE_BLOCKS a task, until each list's are all made.
  $effect(() => {
    const most = Math.max(0, ...shown.map(({ albums }) => Math.ceil(albums.length / perBlock)));
    if (reach >= most) return;
    const t = setTimeout(() => (reach += MORE_BLOCKS));
    return () => clearTimeout(t);
  });
  // An album the panel opened beside the page is brought into sight here (lib/reveal, App): one in a block not made
  // yet is that block first.
  $effect(() =>
    nearFor((subject) => {
      for (const { s, albums } of shown) {
        const at = albums.findIndex((a) => albumSubject(s.id, a.id) === subject);
        if (at >= 0) return document.querySelector(`[data-key="${CSS.escape(`${s.id}:${perBlock}:${layout}:${Math.floor(at / perBlock)}`)}"]`);
      }
      return null;
    }),
  );
  // Its words leave no record, every library answered: the pill says so, from its magnifier (pageView searchNone).
  // None shown though it holds records: why, truly (lib/attribution). Each record's causes are its filter's (the
  // server's `blocked`) and the search where its words leave it out; the answers are the smallest sets that bring any
  // back, the one pointed at the smallest, the last change deciding between equals.
  let blocked = $state.raw<{ for: string; of: ListBlocked | null } | null>(null);
  const SEARCH = { kind: 'search' as const, label: 'Search' };
  let excludedOpen = $state(false);
  const noneShown = $derived(!kept.loader && shown.length > 0 && shown.every(({ albums }) => !albums.length) && (unfiltered ?? sources).some((x) => x.albums.some((a) => recordOn(a, shownIn(x.id)))));
  $effect(() => {
    if (!noneShown || (!explain && !pageView.query.trim())) return void (blocked = null);
    const asked = JSON.stringify([pageView.query, $state.snapshot(filterOf(kind)), prefs.hiddenLibraries]);
    if (untrack(() => blocked?.for) === asked) return;
    let gone = false;
    (explain ? explain() : Promise.resolve(null)).then(
      (b) => !gone && (blocked = { for: asked, of: b }),
      () => !gone && (blocked = { for: asked, of: null }),
    );
    return () => (gone = true);
  });
  /** A record of a library switched on (the owner, 2026-11-02: "Only what's switched on": a number never promises more). */
  const switchedOn = (x: ShelfSource, a: ListedAlbum) => recordOn(a, shownIn(x.id));
  const howManyRecords = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'record' : 'records'}`;
  const attributed = $derived.by(() => {
    if (!noneShown || !blocked) return null;
    const b = blocked.of;
    const words = pageView.query.trim() !== '';
    const causes = [...(b?.causes ?? []), ...(words ? [SEARCH] : [])];
    const search = words ? causes.length - 1 : -1;
    const byKey = new Map<string, number[]>();
    for (const g of b?.groups ?? []) for (const k of g.keys) byKey.set(k, g.causes);
    const groups: { causes: number[]; keys: string[] }[] = [];
    for (const x of unfiltered ?? sources)
      for (const a of x.albums.filter((a) => switchedOn(x, a))) {
        const c = [...(byKey.get(a.id) ?? []), ...(search >= 0 && !matches(x, a) ? [search] : [])];
        if (c.length) groups.push({ causes: c, keys: [a.id] });
      }
    const found = answers(groups);
    const first = pointAt(found, lastOf(causes));
    if (!first) return null;
    const chipOf = (i: number) => causeChip(kind, causes[i], () => (excludedOpen = true));
    const said = (x: Answer) => `${howManyRecords(x.frees)} without`;
    const seen = (e: HTMLElement | null) => (e && e.getClientRects().length > 0 && e.getBoundingClientRect().width > 0 ? e : null);
    const at = (sel: string) => seen(document.querySelector<HTMLElement>(`.page-row ${sel}`));
    // The control that holds the one cause (the magnifier, the type picker beside back, else the Filter button), the
    // Filter button for several; none in sight: in place, no tip.
    const controlOf = (i: number) => (causes[i].kind === 'search' ? at('.lens') : causes[i].key === 'type' ? at('.title-box') : at('.funnel:not(.globe)'));
    const chips = first.causes.map(chipOf);
    return {
      anchor: first.causes.length === 1 ? (controlOf(first.causes[0]) ?? at('.funnel:not(.globe)')) : at('.funnel:not(.globe)'),
      said: said(first),
      chips,
      clearAll: () => chips.forEach((x) => x.onclear?.()),
      more: found.filter((x) => x !== first).slice(0, 2).map((x) => ({ said: `or ${said(x)}`, chips: x.causes.map(chipOf) })),
    };
  });
  // Part of it hidden (a long-press on the lit magnifier or funnel): how many of the records switched on, and each
  // cause keeping one out, the filter's (the server's explain) and the search's, truly (lib/pageView explainHidden).
  explainHidden(async () => {
    const all = (unfiltered ?? sources).flatMap((x) => x.albums.filter((a) => switchedOn(x, a)).map((a) => ({ x, a })));
    const showing = shown.reduce((n, { albums }) => n + albums.length, 0);
    if (showing >= all.length) return null;
    const b = explain ? await explain().catch(() => null) : null;
    const words = pageView.query.trim() !== '';
    const causes = [...(b?.causes ?? []), ...(words ? [SEARCH] : [])];
    const search = words ? causes.length - 1 : -1;
    const byKey = new Map<string, number[]>();
    for (const g of b?.groups ?? []) for (const k of g.keys) byKey.set(k, g.causes);
    const used = new Set<number>();
    for (const { x, a } of all) for (const c of [...(byKey.get(a.id) ?? []), ...(search >= 0 && !matches(x, a) ? [search] : [])]) used.add(c);
    if (!used.size) return null;
    return { said: `${(all.length - showing).toLocaleString()} of ${howManyRecords(all.length)} hidden by`, chips: [...used].sort().map((i) => causeChip(kind, causes[i], () => (excludedOpen = true))) };
  });
  searchNone(
    () =>
      !attributed &&
      shown.length > 0 &&
      shown.every(({ s, albums }) => s.supported && s.albums.length > 0 && !albums.length) &&
      listShows(0, pageView.query, deepFor, deepFailed?.q) === 'empty' && { n: shown.reduce((k, { s }) => k + s.albums.filter((a) => switchedOn(s, a)).length, 0), one: 'record' },
  );
  // How you used them, read when such an order is chosen (and each time again: plays change).
  $effect(() => {
    if (!USE_ORDERS.includes(order)) return;
    for (const s of untrack(() => sources)) loadAlbumUses(s.id);
  });

  // Opened from a search, the words go (lib/globalSearch's leaveSearch); one found by its tracks opens whole, those tracks
  // marked and the first in view (plans.md 0.19: never narrowed to the words).
  const view = (source: string, a: ListedAlbum) => {
    const subject = albumSubject(source, a.id);
    const q = pageView.query.trim();
    if (q) leaveSearch(subject);
    if (q && deep.get(subject)) viewFound(subject, q, true);
    else viewPlaylist(subject);
  };
  /** A flow's front album's facts, its Details (the owner, 2026-10-26: as the player's info): what is known of it. */
  function detailsOf(s: ShelfSource, a: ListedAlbum) {
    const u = useOf(s.id, a.id);
    const lines = [
      { id: 'artist', label: 'Artist', full: a.artist ?? '' },
      { id: 'composer', label: a.composers && a.composers.length > 1 ? 'Composers' : 'Composer', full: (a.composers ?? []).map((c) => c.name).join(', ') },
      { id: 'performers', label: 'Performers', full: (a.performers ?? []).join(', ') },
      { id: 'year', label: 'Year', full: a.year ? String(a.year) : '' },
      { id: 'tracks', label: 'Tracks', full: a.tracks ? String(a.tracks) : '' },
      { id: 'length', label: 'Length', full: a.duration_secs ? clockText(a.duration_secs) : '' },
      { id: 'quality', label: 'Quality', full: quality(a) ?? '' },
      { id: 'added', label: 'Added', full: a.added ? addedOn(a.added) : '' },
      { id: 'plays', label: 'Plays', full: u.plays ? String(u.plays) : '' },
      { id: 'played', label: 'Last played', full: u.played ? addedOn(u.played) : '' },
      { id: 'rating', label: 'Rating', full: u.rating ? '★'.repeat(u.rating) : '' },
    ].filter((l) => l.full);
    return { genres: a.tags ?? [], lines };
  }
  /** Flow: each server's front album, by its place in its list. */
  let flowAt = $state<Record<string, number>>({});
  // A tile shows its title and artist; the value the list is ordered by, when it is neither, is a pill over the cover's
  // upper left corner (decided 2026-10-16).
  const axisOf = (s: ShelfSource, a: ListedAlbum) => {
    if (order === 'year') return a.year ? String(a.year) : null;
    if (order === 'added') return a.added ? addedOn(a.added) : null;
    if (order === 'length') return a.duration_secs ? clockText(a.duration_secs) : null;
    if (order === 'quality') return a.format ? quality(a) : null;
    const u = useOf(s.id, a.id);
    if (order === 'plays') return u.plays ? (u.plays === 1 ? '1 play' : `${u.plays} plays`) : null;
    if (order === 'played') return u.played ? addedOn(u.played) : null;
    if (order === 'rating') return u.rating ? '★'.repeat(u.rating) : null;
    return null;
  };
  // A row ordered by how you used them says the value where it says when the album came (a tile's pill says it too).
  const usedLine = (s: ShelfSource, a: ListedAlbum) => {
    const v = USE_ORDERS.includes(order) ? axisOf(s, a) : null;
    return v && order === 'played' ? `played ${v}` : v;
  };
  const openMenu = (s: ShelfSource, a: ListedAlbum, anchor: DOMRect) => onmenu(s, a, anchor);

  // The table's columns (decision 0042): as many as the list's width allows, in the owner's order (View).
  const tableCols = $derived(table ? fit('albums', width) : []);
  // A tap on a name orders by it, again the other way round, as every table's head does (lib/columnHead).
  const now = $derived<Order<RecordOrderKey>>({ key: order, down });
  const setOrder = (o: Order<RecordOrderKey>) => ((order = o.key), (down = o.down));
  const headSorts = $derived({ title: headSort<RecordOrderKey>('title', now, ALBUM_ORDERS, setOrder) });
  /** A long press on the column names: the View sheet, where the columns are chosen and ordered (the owner,
   *  2026-10-26). */
  let columnsOpen = $state(false);
  const headPress = fromAction(longpress, () => () => (columnsOpen = true));
  // How you used them, read while a column shows it.
  $effect(() => {
    const usesShown = [...card.title, ...card.artist, ...card.lines.flat()].some((c) => c === 'plays' || c === 'lastPlayed' || c === 'rating');
    if (!usesShown && !tableCols.some((c) => c.id === 'plays' || c.id === 'lastPlayed' || c.id === 'rating')) return;
    for (const s of untrack(() => sources)) loadAlbumUses(s.id);
  });
  function cellText(s: ShelfSource, a: ListedAlbum, id: string): string {
    const u = id === 'plays' || id === 'lastPlayed' || id === 'rating' ? useOf(s.id, a.id) : null;
    if (id === 'year') return a.year ? String(a.year) : '';
    if (id === 'tracks') return String(a.tracks);
    if (id === 'length') return a.duration_secs ? clockText(a.duration_secs) : '';
    if (id === 'added') return a.added ? addedOn(a.added) : '';
    if (id === 'plays') return u?.plays ? u.plays.toLocaleString() : '';
    if (id === 'lastPlayed') return u?.played ? addedOn(u.played) : '';
    if (id === 'quality') return quality(a);
    if (id === 'rating') return u?.rating ? '★'.repeat(u.rating) : '';
    return '';
  }
  const cellsOf = (s: ShelfSource, a: ListedAlbum): Cell[] =>
    tableCols.map((c) => ({ ...c, text: cellText(s, a, c.id), warn: c.id === 'quality' && weak(a) }));
  const headCells = $derived<Cell[]>(headCellsOf(tableCols, (id) => columnOrder<RecordOrderKey>('albums', id), now, ALBUM_ORDERS, setOrder));

  // Select: the ticked albums by `source/id`; null while not selecting.
  let selecting = $state<Set<string> | null>(null);
  const keyOf = (s: ShelfSource, a: ListedAlbum) => `${s.id}/${a.id}`;
  function startSelect(s?: ShelfSource, a?: ListedAlbum) {
    navigator.vibrate?.(8);
    selecting = new Set(s && a ? [keyOf(s, a)] : []);
  }
  function tick(s: ShelfSource, a: ListedAlbum) {
    if (!selecting) return;
    const next = new Set(selecting);
    const k = keyOf(s, a);
    if (next.has(k)) next.delete(k);
    else next.add(k);
    selecting = next;
  }
  const all = $derived(shown.flatMap(({ s, albums }) => albums.map((a) => ({ s, a }))));
  // In select mode a long-press asks what to tick: all, none or the others (lib/SelectSheet).
  let selectSheet = $state(false);
  function selectWhich(which: 'all' | 'none' | 'others') {
    const keys = all.map((x) => keyOf(x.s, x.a));
    selecting = new Set(which === 'all' ? keys : which === 'none' ? [] : keys.filter((k) => !selecting?.has(k)));
  }
  const ticked = $derived(selecting ? all.filter((x) => selecting!.has(keyOf(x.s, x.a))) : []);
  const tickedFav = $derived(ticked.length > 0 && ticked.every((x) => isFavorite(x.s.id, x.a.id)));
  // The albums' hearts (the bar's, the Library's Favourites only): each server's list, asked for when the list shows
  // and again when a selection starts.
  const sourceIds = $derived(sources.map((s) => s.id).join('\n'));
  const choosing = $derived(selecting !== null);
  $effect(() => {
    void choosing;
    for (const id of sourceIds.split('\n')) if (id) loadAlbumFavorites(id);
  });
  // Esc ends it (while no menu of its own is open).
  $effect(() => {
    if (!selecting) return;
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && !document.querySelector('[role="dialog"]') && (selecting = null);
    addEventListener('keydown', esc);
    return () => removeEventListener('keydown', esc);
  });
  // A long-press opens the album's menu (decision 0058: the menu in the lists; Select is the header's); in select mode it
  // asks what to tick.
  const longPress = (s: ShelfSource, a: ListedAlbum) => fromAction(longpress, () => (rect: DOMRect) => (selecting ? (selectSheet = true) : openMenu(s, a, rect)));

  const listOf = () => ticked.map((x) => ({ source: x.s.id, a: x.a }));
  async function playTicked(mode: 'play' | 'next' | 'last') {
    const list = listOf();
    if (!list.length) return;
    navigator.vibrate?.(8);
    selecting = null;
    try {
      // One album: the server's choice of it (decision 0059); several: their tracks, album after album, through the
      // same path (the device's own albums as before).
      if (list.length === 1 && list[0].source !== DEVICE) await playCollection({ kind: 'album', source: list[0].source, id: list[0].a.id }, mode, list[0].a.title);
      else if (list.every((x) => x.source !== DEVICE)) {
        const tracks = await tracksOfAlbums(list);
        await playCollection({ kind: 'tracks', source: list[0].source, ids: tracks.map((t) => t.id) }, mode, `${list.length} albums`);
      } else await playAlbums(list, mode);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }
  /** The heart on the ticked albums: all favourites, or none when all already are. Shown at once, back on a refusal.
   *  Many ask first (lib/many), the selection kept on Cancel. */
  function favouriteTicked() {
    const list = [...ticked];
    const on = !tickedFav;
    const n = plural(list.length, recordsWord(list.map((x) => x.a.type)));
    askIfMany(list.length, { title: on ? `Favourite ${n}?` : `Unfavourite ${n}?`, label: on ? `Favourite ${n}` : `Unfavourite ${n}`, icon: 'heart' }, async () => {
      navigator.vibrate?.(8);
      selecting = null;
      for (const x of list) setFavorite(x.s.id, x.a.id, on);
      const failed = await fewAtATime(list, (x) => setAlbumFavorite(x.s.id, x.a.id, on));
      for (const x of failed) setFavorite(x.s.id, x.a.id, !on);
      if (failed.length) toast.fail(null, "The favourites didn't all change");
    });
  }

  /** The one ticked album's menu (a tile's menu is this way). */
  // The select bar's ⋮ (decision 0058): one album, its own menu; several, the menu of their tracks (lib/SelectionMenu)
  // with what one album's menu has besides (the owner, 2026-10-27: what one has, several have; lib/SeveralAlbums), the
  // ticked ones kept with it.
  let several = $state<{ title: string; tracks: LocalTrack[]; list: { s: ShelfSource; a: ListedAlbum }[] } | null>(null);
  /** Delete's or Move's question for several, once their menu has closed. */
  let asking = $state<Ask | null>(null);
  /** Several records' Edit (lib/RecordEdit), once their menu has closed. */
  let editing = $state<ListedAlbum[] | null>(null);
  async function menuOfTicked(e: MouseEvent) {
    const x = ticked[0];
    if (!x) return;
    const anchor = (e.currentTarget as HTMLElement).getBoundingClientRect();
    if (ticked.length === 1) {
      selecting = null;
      return openMenu(x.s, x.a, anchor);
    }
    const list = ticked.map((t) => ({ source: t.s.id, a: t.a }));
    const kept = [...ticked];
    try {
      several = { title: `${list.length} albums`, tracks: await tracksOfAlbums(list), list: kept };
    } catch (err) {
      toast.fail(err, "Their tracks couldn't be read");
    }
  }
</script>

{#snippet why(s: ShelfSource, a: ListedAlbum)}
  <!-- Found by a track (the server's deep search, decision 0072): which, and how many of its tracks match (lib/search matchLine). -->
  {@const d = deepOf(s, a)}
  {#if d}<span class="why">{matchLine([d], 'album')}</span>{/if}
{/snippet}

<div class="lists" class:table bind:clientWidth={width}>
  {#each shown as { s, albums } (s.id)}
    {#if sources.length > 1}<h2>{s.label}</h2>{/if}
    {#if !s.supported}
      <p class="empty">{s.label} can't list records.</p>
    {:else if s.error && s.albums.length === 0}
      <p class="error" role="alert" {@attach shownLine(s.error, 'AlbumShelf')}>{s.error}</p>
    {:else if listShows(albums.length, pageView.query, deepFor, deepFailed?.q) === 'asking'}
      <!-- Searching: the server's finds not in yet, so nothing said before the answer (lib/search listShows). -->
      <Asking now={kept.loader} room="page" />
    {:else if listShows(albums.length, pageView.query, deepFor, deepFailed?.q) === 'failed' && deepFailed}
      <Notice text={deepFailed.text} onretry={() => ((deepFailed = null), deepAgain++)} away="Searching their tracks needs Cratarr." />
    {:else if albums.length === 0}
      <!-- None shown: none at all, or the search or the libraries switched off leave none (it said "0 albums" over
           empty column headings, the owner 2026-10-23). Words that match no record say so, not the libraries (under a
           crate card of 229 tracks it read as a contradiction; the owner, 2026-10-31). -->
      {#if attributed && s === shown[0].s}{#if !pageCovered()}<NothingPopover anchor={attributed.anchor} said={attributed.said} chips={attributed.chips} onclearall={attributed.clearAll} more={attributed.more} />{/if}
      {:else if attributed}<!-- said once, above -->
      {:else if !s.albums.length}<p class="empty">{empty}</p>
      {:else if !pageView.none}<p class="empty">{pageView.query.trim() ? 'No records match.' : 'None in the libraries switched on match.'}</p>{/if}
    {:else}
      <ListHead
        fields={headFields}
        bind:value={() => (ranked ? 'bestMatch' : order), pickOrder}
        bind:down={() => (ranked ? false : down), (d) => ranked || (down = d)}
        count={`${howMany(albums.length, recordsWord(albums.map((a) => a.type)))}${countMore ? ` · ${countMore}` : ''}`}
        selecting={!!selecting}
        onselect={() => (selecting ? (selecting = null) : startSelect())}
        countOnly={layout === 'flow'}
      />
      {#if tableCols.length}
        <!-- The table's column names, a row of the same shape so they line up; a tap on one orders by it. -->
        <Row size="large" as="div" head title="Title" cells={headCells} sorts={headSorts} attach={headPress}>
          {#snippet front()}<span class="cover-space"></span>{/snippet}
          {#snippet action()}<span></span>{/snippet}
        </Row>
      {/if}
      {#if layout === 'flow'}
        <!-- Flow (the owner, 2026-10-23: digging through the albums): the list in its order as a coverflow, the front
             album named under it; a tap on it views it (in select mode ticks it, a ticked one highlighted), one
             beside it comes to the front. -->
        {@const front = albums[flowAt[s.id] ?? 0]}
        <FlowStage
          seed="albums:{s.id}"
          covers={albums.map((a) => albumCoverUrl(s.id, a.id))}
          marked={selecting ? albums.map((a) => selecting!.has(keyOf(s, a))) : undefined}
          front={front ? { title: front.title, by: [front.artist ?? 'Unknown artist', front.year].filter(Boolean).join(' · ') } : null}
          onopen={(i) => (selecting ? tick(s, albums[i]) : view(s.id, albums[i]))}
          onfront={(i) => (flowAt[s.id] = i)}
          onmenu={(i, rect) => (selecting ? (selectSheet = true) : openMenu(s, albums[i], rect))}
          onname={() => front && view(s.id, front)}
          onplay={() => front && playOf(s, front)}
          canPlay={albumPlay.starting === null && !(front && albumAway(s.id, front.id))}
          playing={!!front && albumPlay.starting === front.id}
          details={front ? detailsOf(s, front) : null}
        />
      {:else}
      {@const all = blocksOf(albums)}
      {#each all.slice(0, reach) as block, bi (`${s.id}:${perBlock}:${layout}:${bi}`)}
        {@const key = `${s.id}:${perBlock}:${layout}:${bi}`}
        {@const made = blocks.made(key, bi === 0)}
        <div class="block" {@attach blocks.watch(key, Math.ceil(block.length / cols))} style:height={made ? null : `${blocks.heights[key] ?? estimate(block.length)}px`}>
          {#if made}
      <ul class={layout} style:--min="{minPx}px">
        {#each block as a (a.id)}
          {@const here = playing?.album_id === a.id}
          {@const viewed = panelBeside() && panel.viewed === albumSubject(s.id, a.id)}
          {@const on = !!selecting && selecting.has(keyOf(s, a))}
          {@const gone = albumAway(s.id, a.id)}
          <li class:playing={here} class:ticked={on} data-subject={albumSubject(s.id, a.id)}>
            {#if layout === 'grid'}
              <Tile
                title={a.title}
                dots={tileDots(s, a)}
                tag={axisOf(s, a)}
                label={selecting ? `${on ? 'Untick' : 'Tick'} ${a.title}` : `View ${a.title}`}
                active={viewed || on}
                strong={here}
                off={gone}
                onclick={() => (selecting ? tick(s, a) : view(s.id, a))}
                attach={longPress(s, a)}
              >
                {#snippet image()}{@render cover(s, a)}{/snippet}
                {#snippet sub()}
                  <span class="line">{byline(a)}{@render artistChips(s, a, here)}</span>
                  {@render why(s, a)}
                  {@render lines(s, a, here)}
                  {@render extra?.(s, a)}
                {/snippet}
                {#snippet over()}{#if !selecting}{@render coverChips(s, a)}{/if}<CoverWait waiting={opening(albumSubject(s.id, a.id))} />{/snippet}
                {#snippet action()}{#if selecting}{@render tickOf(s, a)}{/if}{/snippet}
              </Tile>
            {:else if table}
              <Row
                size="large"
                title={a.title}
                cells={tableCols.length ? cellsOf(s, a) : undefined}
                label={selecting ? `${on ? 'Untick' : 'Tick'} ${a.title}` : `View ${a.title}`}
                active={viewed}
                off={gone}
                onclick={() => (selecting ? tick(s, a) : view(s.id, a))}
                attach={longPress(s, a)}
              >
                {#snippet front()}{@render playCover(s, a)}{/snippet}
                {#snippet badges()}
                  {#each dotsIn(s, a) as dot (dot.id)}<i class="dot" style:background={dot.colour} role="img" aria-label={dot.name}></i>{/each}
                {/snippet}
                {#snippet sub()}{byline(a)}{#if here}<span class="now"> · playing</span>{/if}{@render why(s, a)}{/snippet}
                {#snippet action()}
                  {#if selecting}{@render tickOf(s, a)}{:else}
                    <button class="icon" aria-label="Menu of {a.title}" title="Menu" onclick={(e) => openMenu(s, a, e.currentTarget.getBoundingClientRect())}
                      ><Icon name="moreVert" size={22} /></button
                    >
                  {/if}
                {/snippet}
              </Row>
            {:else}
              <Row
                size="xl"
                title={a.title}
                label={selecting ? `${on ? 'Untick' : 'Tick'} ${a.title}` : `View ${a.title}`}
                active={viewed}
                off={gone}
                onclick={() => (selecting ? tick(s, a) : view(s.id, a))}
                attach={longPress(s, a)}
              >
                {#snippet front()}{@render playCover(s, a, card.cover)}{/snippet}
                {#snippet badges()}
                  {#each card.title as id (id)}<CardChip {id} source={s.id} {a} place="title" dots={dotsIn(s, a)} {here} used={usedLine(s, a)} />{/each}
                {/snippet}
                {#snippet sub()}
                  <span class="artist">{byline(a)}{@render artistChips(s, a, here)}</span>
                  {@render why(s, a)}
                  {@render lines(s, a, here)}
                  {@render extra?.(s, a)}
                {/snippet}
                {#snippet action()}
                  {#if selecting}{@render tickOf(s, a)}{:else}
                    <button class="icon" aria-label="Menu of {a.title}" title="Menu" onclick={(e) => openMenu(s, a, e.currentTarget.getBoundingClientRect())}
                      ><Icon name="moreVert" size={22} /></button
                    >
                  {/if}
                {/snippet}
              </Row>
            {/if}
          </li>
        {/each}
      </ul>
          {/if}
        </div>
      {/each}
      {#if all.length > reach}<div class="block" style:height="{estimate(albums.length - reach * perBlock)}px"></div>{/if}
      {/if}
    {/if}
  {/each}
  {#if selecting}
    <SelectBar label="Selected albums" count="{ticked.length}/{all.length}" onclose={() => (selecting = null)} place="page" every={{ all: !!all.length && ticked.length === all.length, onall: () => selectWhich('all'), onnone: () => selectWhich('none') }}>
      {#if actions}
        {@render actions(ticked, () => (selecting = null))}
        <button aria-label="Menu of the ticked albums" title="More" disabled={!ticked.length} onclick={menuOfTicked}><Icon name="moreVert" size={24} /></button>
      {:else}
      <button aria-label="Play" title="Play" disabled={!ticked.length} onclick={() => playTicked('play')}><Icon name="play" size={24} /></button>
      <button aria-label="Play next" title="Play next" disabled={!ticked.length} onclick={() => playTicked('next')}><Icon name="playNext" size={24} /></button>
      <button aria-label="Add to queue" title="Add to queue" disabled={!ticked.length} onclick={() => playTicked('last')}><Icon name="listAdd" size={24} /></button>
      <button class:fav={tickedFav} aria-pressed={tickedFav} aria-label="Favourite" title="Favourite" disabled={!ticked.length} onclick={favouriteTicked}
        ><Icon name="heart" size={24} /></button
      >
      <button aria-label="Menu of the ticked albums" title="More" disabled={!ticked.length} onclick={menuOfTicked}><Icon name="moreVert" size={24} /></button>
      {/if}
    </SelectBar>
  {/if}
</div>

<!-- An album's tick while selecting: at a row's end, over a tile's corner. -->
{#snippet tickOf(s: ShelfSource, a: ListedAlbum)}
  {@const on = !!selecting && selecting.has(keyOf(s, a))}
  <button class="icon tick" class:on role="checkbox" aria-checked={on} aria-label="Select {a.title}" onclick={() => tick(s, a)}
    ><ChoiceMark kind="several" on={on} /></button
  >
{/snippet}

<!-- An album's cover (no heart on it: the owner, 2026-10-27). -->
{#snippet cover(s: ShelfSource, a: ListedAlbum)}
  <span class="art"><Cover src={albumCoverUrl(s.id, a.id)} /></span>
{/snippet}

<!-- A row's cover (the owner, 2026-10-27): a tap on it opens the album, as on the rest of the row; Play alone plays (lib/CoverPlay),
     in its upper right corner where the card puts it nowhere else, and it dims with the ring while it opens, when that takes long. -->
{#snippet playCover(s: ShelfSource, a: ListedAlbum, chips: CoverZones = { upperRight: 'play' })}
  {#if selecting}
    <button class="cover plays" aria-label="Select {a.title}" title="Select" onclick={() => tick(s, a)}>{@render cover(s, a)}</button>
  {:else}
    <span class="cover"
      ><button class="open" aria-label="View {a.title}" onclick={() => view(s.id, a)}>{@render cover(s, a)}</button>{@render coverChips(s, a, chips, true)}<CoverWait
        waiting={opening(albumSubject(s.id, a.id))}
        size={28}
      /></span
    >
  {/if}
{/snippet}

<!-- A card's chips after the artist (APP-2, lib/cardLayout). -->
{#snippet artistChips(s: ShelfSource, a: ListedAlbum, here: boolean)}
  {#each card.artist as id (id)}<CardChip {id} source={s.id} {a} place="artist" dots={dotsIn(s, a)} {here} used={usedLine(s, a)} />{/each}
{/snippet}

<!-- A card's lines of chips of their own (APP-2, lib/cardLayout): each line as the row's facts line looked. -->
{#snippet lines(s: ShelfSource, a: ListedAlbum, here: boolean)}
  {#each card.lines as line, i (i)}
    <span class="facts">{#each line as id (id)}<CardChip {id} source={s.id} {a} place="line" dots={dotsIn(s, a)} {here} used={usedLine(s, a)} />{/each}</span>
  {/each}
{/snippet}

<!-- What a card puts on the cover, each in its zone (lib/cardLayout's drawn: the middle alone while it holds one, #9): its play
     button, its heart (drawn as Play is, a mark: the owner, 2026-12-14). -->
{#snippet coverChips(s: ShelfSource, a: ListedAlbum, chips: CoverZones = card.cover, small = false)}
  {#each drawn(chips) as [at, id] (at)}
    {#if id === 'play'}{@render play(s, a, small, at)}{/if}
    {#if id === 'heart' && isFavorite(s.id, a.id)}<span class="cover-heart" class:small data-at={at} role="img" aria-label="Favourite"><Icon name="heart" size={small ? 13 : 17} /></span>{/if}
  {/each}
{/snippet}

<!-- Play, in its zone of the cover (lib/CoverPlay; the upper right unless the card puts it elsewhere): the only thing on a cover that
     plays. Gone where nothing of it can. -->
{#snippet play(s: ShelfSource, a: ListedAlbum, small = false, at: Spot = 'upperRight')}
  {#if !albumAway(s.id, a.id)}
    <CoverPlay label={a.title} album={a.id} {small} {at} busy={albumPlay.starting === a.id} disabled={albumPlay.starting !== null} onplay={() => playOf(s, a)} />
  {/if}
{/snippet}

{#snippet severalExtra(close: () => void)}
  {#if several}<SeveralAlbums list={several.list} tracks={several.tracks} {close} onask={(q) => (asking = q)} onedit={(them) => (editing = them)} />{/if}
{/snippet}

{#if several}
  <SelectionMenu
    title={several.title}
    tracks={several.tracks}
    chips={[plural(several.list.length, recordsWord(several.list.map((x) => x.a.type)))]}
    extra={severalExtra}
    onclose={() => (several = null)}
    ondone={() => ((several = null), (selecting = null))}
  />
{/if}
{#if editing}
  <RecordEdit source="cratarr" albums={editing} onclose={() => (editing = null)} />
{/if}
{#if asking}
  {@const q = asking}
  <ConfirmSheet title={q.title} text={q.text} label={q.label} icon={q.icon} onconfirm={q.go} onclose={() => (asking = null)} />
{/if}

{#if columnsOpen}<ViewSheet page="library" kind="albums" onclose={() => (columnsOpen = false)} />{/if}
{#if selectSheet}
  <SelectSheet onall={() => selectWhich('all')} onnone={() => selectWhich('none')} onothers={() => selectWhich('others')} onclose={() => (selectSheet = false)} />
{/if}

{#if excludedOpen}<ExcludedSheet onclose={() => (excludedOpen = false)} />{/if}

<style>
  h2 {
    margin: 24px 0 6px;
    font-size: 1rem;
  }

  /* As the other pages' "No playlists match." (Playlists .empty): a plain fact, not an error. */
  .empty {
    margin-top: 32px;
    text-align: center;
    color: var(--muted);
  }

  .error {
    color: var(--danger-ink);
  }

  /* In columns, as the playlist chips are (lib/zoom.ts). A size wider than the room there is takes the room: the
     largest rows (680 px) scrolled a tablet in portrait sideways (the owner, 2026-10-29). */
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(var(--min), 100%), 1fr));
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    min-width: 0;
  }

  /* A block of whole grid rows (made while near, else an empty box its height); the grid's gap between blocks too. */
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .block + .block {
    margin-top: 10px;
  }

  /* A table (decision 0042): one album a line, the lines touching, a smaller cover in front. */
  ul.table {
    display: block;
  }

  .table .block + .block {
    margin-top: 0;
  }

  ul.table .cover,
  .cover-space {
    width: 48px;
    height: 48px;
    /* As far from the title as a track's cover is (lib/Row's large gap and this make its 10 px). */
    margin-right: 6px;
  }

  .cover-space {
    display: block;
    height: 0;
  }

  .cover {
    position: relative;
    flex: none;
    display: block;
    width: 72px;
    height: 72px;
    border-radius: 8px;
    overflow: hidden;
    background: var(--surface);
  }

  /* A ticked album: a row lighter across its whole width (a tile has the border); the tick in the accent. */
  li.ticked {
    --row-bg: color-mix(in srgb, var(--text) 10%, transparent);
  }

  .tick :global(svg) {
    opacity: 0.7;
  }

  .tick.on {
    color: var(--accent-ink);
  }

  .tick.on :global(svg) {
    opacity: 1;
  }

  /* A tile's tick over its corner, where Play is otherwise: round, on the cover. */
  ul.grid .tick {
    border-radius: 50%;
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    color: var(--text);
  }

  ul.grid .tick.on {
    background: var(--accent);
    color: var(--accent-text);
  }

  /* A cover that is a button (selecting: it ticks). */
  .cover.plays {
    position: relative;
    padding: 0;
    border: 0;
    cursor: pointer;
  }

  .cover.plays:disabled {
    cursor: default;
  }

  .cover > .art,
  .cover > .open {
    display: block;
    width: 100%;
    height: 100%;
  }

  .open {
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }

  .art {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
  }

  .none {
    box-sizing: border-box;
    border: 1px solid var(--border);
    border-radius: inherit;
  }

  .artist {
    color: var(--muted);
    font-weight: 400;
  }

  .artist {
    display: block;
    font-size: 0.9rem;
  }

  /* Why an album is there when only one of its tracks matched (decision 0072). */
  .why {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    overflow: hidden;
    color: var(--accent-ink);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .line {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin-top: 2px;
    color: var(--muted);
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
  }

  .now {
    color: var(--accent-ink);
    font-weight: 600;
  }


  /* A card's heart on its cover (APP-2): its lower left corner, as the play button has the upper right; drawn as Play is
     (lib/CoverPlay), the accent's circle with a dark heart, a mark that a tap goes through (the owner, 2026-12-14). */
  .cover-heart {
    position: absolute;
    left: 6px;
    bottom: 6px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.35);
    pointer-events: none;
  }

  .cover-heart.small {
    left: 3px;
    bottom: 3px;
    width: 22px;
    height: 22px;
  }

  .cover-heart :global(svg) {
    fill: currentColor;
  }

  /* Its zone on the card (lib/cardLayout, #9), where Play would be in it (lib/CoverPlay): the lower left unless the card puts it
     elsewhere; the middle larger. */
  .cover-heart[data-at='upperLeft'] {
    top: 6px;
    bottom: auto;
  }

  .cover-heart[data-at='upperRight'] {
    top: 6px;
    right: 6px;
    bottom: auto;
    left: auto;
  }

  .cover-heart[data-at='lowerRight'] {
    right: 6px;
    left: auto;
  }

  .cover-heart.small[data-at='upperLeft'] {
    top: 3px;
  }

  .cover-heart.small[data-at='upperRight'] {
    top: 3px;
    right: 3px;
  }

  .cover-heart.small[data-at='lowerRight'] {
    right: 3px;
  }

  .cover-heart[data-at='middle'] {
    top: 50%;
    bottom: auto;
    left: 50%;
    width: 48px;
    height: 48px;
    transform: translate(-50%, -50%);
  }

  .cover-heart.small[data-at='middle'] {
    width: 32px;
    height: 32px;
  }

  .cover-heart[data-at='middle'] :global(svg) {
    width: 26px;
    height: 26px;
  }

  .cover-heart.small[data-at='middle'] :global(svg) {
    width: 18px;
    height: 18px;
  }

  ul.rows li.playing,
  ul.table li.playing {
    border-radius: 12px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }

  /* The play button's busy state while its album starts. */
  li :global(button[aria-busy='true']) {
    opacity: 0.6;
  }

</style>
