// The panel's subject (decisions 0023, 0025): the player, or what is viewed lying under it: a selection of one or more
// playlists in tabs (Tracks, Export, Repair, Sync; Info is a step of their menu since 2026-11-02), a crate (`crate:…`, its builder `crate-new`, `crate-edit:…`),
// an album (`album:<server>/<id>`), or a label (`label:la-<n>`, lib/labelPage).
// It is in the address as `?view=…` (repeated for each playlist) and `&tab=…` on whichever page shows (a reload brings
// it back), and it stays viewed across pages: the navigation keeps it in its links (`keepViewed`).
// The panel keeps its own history (its trail, below; the owner, 2026-11-02). One step of the page's history stands for the
// trail, so Back (the device's, the browser's, Android's gesture in the app) steps back through it, closes the panel, and
// only then moves the page: over the page and beside it alike (BACK, the owner 2026-11-20, in place of 2026-11-02's "the
// page's Back leaves the beside panel as it is"). Beside the list a page keeps it by (Settings, Health on a roomy window), its
// first level is the page's own part: Back walks what was opened over it, and then moves the page.

import { leaveOnArrival } from './navStep.svelte';
import { addressOf, HOME, hrefOf, ownWordsHere, pageHere, wordsIn, type PageId } from './addresses';
import { prefs, type ListFilter } from './prefs.svelte';
import { LABEL, labelAddress } from './labelPage';
import type { Moved } from './panelMotion';
import { shown } from './pageLog';

export type Tab = 'tracks' | 'export' | 'repair' | 'sync';
export const TABS: { tab: Tab; label: string }[] = [
  { tab: 'tracks', label: 'Tracks' },
  { tab: 'export', label: 'Export' },
  { tab: 'repair', label: 'Repair' },
  { tab: 'sync', label: 'Sync' },
];
const isTab = (t: string | null): t is Tab => TABS.some((x) => x.tab === t);

/** An album in the address, and back. An id that names none (none, or a missing value's word written in: "undefined", "null";
 *  production, 2026-12-10) is no album. */
const ALBUM = 'album:';
export const albumSubject = (source: string, id: string) => `${ALBUM}${source}/${id}`;
export function albumOf(viewed: string | null): { source: string; id: string } | null {
  if (!viewed?.startsWith(ALBUM)) return null;
  const rest = viewed.slice(ALBUM.length);
  const at = rest.lastIndexOf('/');
  const id = at > 0 ? rest.slice(at + 1) : '';
  return id && id !== 'undefined' && id !== 'null' ? { source: rest.slice(0, at), id } : null;
}

/** The views the panel may open: a record's with no record never (0.19.2; production, 2026-12-10 00:32, viewed
 *  `album:cratarr/undefined` and the server refused its three reads). Each refused is a page line naming its opener (`from`, a
 *  stack's frames, or the address), so the next one says who made it. */
function viewable(names: string[], from: () => string): string[] {
  const kept = names.filter((n) => !n.startsWith(ALBUM) || albumOf(n));
  for (const n of names) if (!kept.includes(n)) shown(`A record's view with no record was not opened: ${n}, from ${from()}`, 'panel');
  return kept;
}
/** Who called: the stack's frames above the panel's own, each its function and its file's place (no address). */
const opener = () =>
  (new Error().stack ?? '')
    .split('\n')
    .slice(1)
    .map((f) => f.trim().replace(/^at /, '').replace(/\(?[a-z]+:\/\/[^)\s]*\/([^/)\s]+)\)?/i, '($1)'))
    .filter((f) => !/^(opener|viewable|step|swap)\b/.test(f))
    .slice(0, 8)
    .join(' < ');

/** An artist in the address (`artist:<server>/<name>`, decided 2026-10-16), Cratarr's own by their id for life
 *  (`artist:cratarr/ar-<n>`, W10), else by name as the albums credit them; and all their tracks, most played first
 *  (`artist-tracks:`, their Top recommendations' ›). */
const ARTIST = 'artist:';
const ARTIST_TRACKS = 'artist-tracks:';
export const artistSubject = (source: string, name: string, tracks = false) => `${tracks ? ARTIST_TRACKS : ARTIST}${source}/${name}`;
export function artistOf(viewed: string | null): { source: string; name: string; tracks: boolean } | null {
  const tracks = !!viewed?.startsWith(ARTIST_TRACKS);
  if (!tracks && !viewed?.startsWith(ARTIST)) return null;
  const rest = viewed!.slice((tracks ? ARTIST_TRACKS : ARTIST).length);
  // A server's id has no slash; a name may.
  const at = rest.indexOf('/');
  return at > 0 && at < rest.length - 1 ? { source: rest.slice(0, at), name: rest.slice(at + 1), tracks } : null;
}

/** A server's playlist in its mode (decision 0098): `server-playlist:<source>/<id>`, as an album is named. */
const SERVER_PLAYLIST = 'server-playlist:';
export const serverPlaylistSubject = (source: string, id: string) => `${SERVER_PLAYLIST}${source}/${id}`;
export function serverPlaylistOf(viewed: string | null): { source: string; id: string } | null {
  if (!viewed?.startsWith(SERVER_PLAYLIST)) return null;
  const rest = viewed.slice(SERVER_PLAYLIST.length);
  const at = rest.lastIndexOf('/');
  return at > 0 && at < rest.length - 1 ? { source: rest.slice(0, at), id: rest.slice(at + 1) } : null;
}

/** A crate, its builder, an album or an artist: a subject of one, without tabs (decision 0025). */
/** A playlist being made: the panel's edit mode, with no playlist yet (New playlist, as `crate-new` is New crate). */
export const NEW_PLAYLIST = 'playlist-new';

/** A part of the settings (`settings:libraries`), opened from the Settings page's list (lib/SettingsPanel); a thing's
 *  own page in it after a slash (`settings:connections/jellyfin`, the settings' North Star, 2026-10-19). */
export const SETTINGS = 'settings:';
export const settingsOf = (viewed: string | null) => (viewed?.startsWith(SETTINGS) ? viewed.slice(SETTINGS.length).split('/')[0] : null);
/** The thing whose own page shows in a part of the settings, if one does. */
export function settingsThing(viewed: string | null): string | null {
  if (!viewed?.startsWith(SETTINGS)) return null;
  const at = viewed.indexOf('/', SETTINGS.length);
  return at < 0 ? null : decodeURIComponent(viewed.slice(at + 1));
}
/** A thing's own page in a part of the settings (a server, a library, a Kodi, a user): a step of its own, which Back
 *  (or the page's back button, backFromThing) returns from. */
export function openThing(part: string, thing: string) {
  openStep(`${SETTINGS}${part}/${encodeURIComponent(thing)}`);
}
/** A page one step deeper in the panel (a part's thing, a problem's item): a step of its own, which back returns from
 *  (backFromStep). */
export function openStep(subject: string) {
  panel.playerTop = false;
  step([subject], 'tracks', 'thing');
}
/** Back from a thing's page to its part: the step it was opened as, or else the part in its place (opened by its
 *  address, or the thing gone). */
export function backFromThing(part: string) {
  backFromStep(`${SETTINGS}${part}`);
}
/** Back from a step deeper to `subject`: the step it was opened as, or else `subject` in its place. */
export function backFromStep(subject: string) {
  if (trail.at(-1)?.how === 'thing' && trail.length > 1) return backOne();
  swap([subject], 'tracks');
}

/** A problem of Health (`health:<its key>`), opened from the Health page's cards (lib/HealthPanel), as Settings' parts. */
export const HEALTH = 'health:';
export const healthOf = (viewed: string | null) => (viewed?.startsWith(HEALTH) ? viewed.slice(HEALTH.length).split('/')[0] : null);
/** What a Health part shows a step deeper (Changes to files' plan or run, decision 0092), if anything. */
export function healthThing(viewed: string | null): string | null {
  if (!viewed?.startsWith(HEALTH)) return null;
  const at = viewed.indexOf('/', HEALTH.length);
  return at < 0 ? null : decodeURIComponent(viewed.slice(at + 1));
}
/** A view of Insights (`insights:history`, lib/InsightsPanel), opened from its page's list, as a part of the settings
 *  is (the owner, 2026-10-24). */
export const INSIGHTS = 'insights:';
export const insightsOf = (viewed: string | null) => (viewed?.startsWith(INSIGHTS) ? viewed.slice(INSIGHTS.length) : null);

/** A list of Requests (`requests:mine`, lib/RequestsPanel), opened from its page's index, as Insights' views are (the
 *  owner, 2026-10-24). */
export const REQUESTS = 'requests:';
export const requestsOf = (viewed: string | null) => (viewed?.startsWith(REQUESTS) ? viewed.slice(REQUESTS.length) : null);
/** A list of Downloads (`downloads:synced`, lib/DownloadsPanel), opened from its page's index, as Requests' are (the
 *  owner, 2026-10-24: these pages have their own panels, never the content panel). */
export const DOWNLOADS = 'downloads:';
export const downloadsOf = (viewed: string | null) => (viewed?.startsWith(DOWNLOADS) ? viewed.slice(DOWNLOADS.length) : null);

export const isSingleSubject = (viewed: string | null) =>
  !!viewed &&
  (viewed.startsWith(INSIGHTS) ||
    viewed.startsWith(REQUESTS) ||
    viewed.startsWith(DOWNLOADS) || viewed.startsWith(HEALTH) || viewed.startsWith('crate:') || viewed === 'crate-new' || viewed.startsWith('crate-edit:') || viewed === NEW_PLAYLIST || viewed.startsWith(SETTINGS) || viewed.startsWith(ALBUM) || viewed.startsWith(LABEL) || artistOf(viewed) !== null);

export const panel = $state({
  /** What is viewed: the (first) playlist's id, a crate's or an album's key; null when the panel shows the player only. */
  viewed: null as string | null,
  /** What the panel shows: `viewed` once it is ready there (lib/Hold), which a page marks as open. */
  shown: null as string | null,
  /** The playlists selected, in the order ticked; empty for a crate. */
  selection: [] as string[],
  tab: 'tracks' as Tab,
  /** The player shows over what is viewed (the mini-player was tapped); folding the player shows it again. */
  playerTop: false,
  /** The page keeps the panel beside its list (Settings, Health, Insights, Downloads on a roomy window): its place
   *  cannot change there, so nothing offers to (PanelPlace). */
  split: false,
  /** What it showed when the page was entered (openedHere). */
  arrived: null as string | null,
  /** Bumped when the viewed playlist is viewed again: its view scrolls back to the top. */
  again: 0,
  /** The track a link to `subject` came for (a track's Go to album, a track found by global search): its list scrolls
   *  to it and marks it (lib/reveal). `n` counts the links, so the same one again scrolls to it again. */
  /** What the panel was opened for (lib/reveal): one track (a track found, Go to album), or the words a set was found deep by
   *  (search's deep find, plans.md 0.19: every track they match marked, the first in view); `n` a new ask. */
  mark: null as { subject: string; track?: string; words?: string; n: number } | null,
});

const query = () => wordsIn();
/** The page's address, its own words kept (lib/addresses: the Library's composer, Discover's Spotify playlist…). */
const pageAddress = () => addressOf(pageHere(), ownWordsHere());
/** The page's address with `names` viewed on `tab`, its own words kept. */
function address(names: string[], tab: Tab) {
  const q = ownWordsHere();
  for (const n of names) q.append('view', n);
  if (tab !== 'tracks') q.set('tab', tab);
  return addressOf(pageHere(), q);
}

/** A level of the panel's own history: what it shows, on which tab, and how it was reached (`tab`: another tab over its
 *  tracks; `thing`: a step deeper, a thing's own page; else a view, a page's or the panel's own). `n`: which open it is (a
 *  list opened again is a new one); `filters`: its lists' filters as it was left (panelFilters). */
type Step = { names: string[]; tab: Tab; how: 'view' | 'tab' | 'thing'; place?: Place; n?: number; filters?: Record<string, ListFilter> };
let trail: Step[] = [];
let opens = Date.now();
/** A new level: `names` on `tab`; the same list as `was` (another tab of it, the same view again), the same open, with its filters. */
function level(names: string[], tab: Tab, how: Step['how'], was?: Step): Step {
  const same = !!was && names.join('\n') === was.names.join('\n');
  return same ? { names, tab, how, n: was!.n, filters: was!.filters } : { names, tab, how, n: ++opens };
}

/** The panel's filters (0.19.2, the owner 2026-12-07: a panel's filter works on the panel, and is temporary), by kind of list
 *  (lib/listFilter): the level shown's. A list opened starts with none; a level reached by Back has those it was left with,
 *  riding with it as its place does. Never remembered past the panel's history. */
export const panelFilters = $state<{ now: Record<string, ListFilter> }>({ now: {} });
/** The open whose filters panelFilters holds. */
let filtersOf: number | undefined;
function filtersHere(t: Step | null) {
  if (t?.n !== undefined && t.n === filtersOf) return;
  filtersOf = t?.n;
  panelFilters.now = reached === 'back' && t?.filters ? structuredClone(t.filters) : {};
}
/** The panel's filters changed: kept with the level shown (into the page's history too where a guard stands for the trail). */
export function keepFilters() {
  const t = trail.at(-1);
  if (!t) return;
  t.filters = $state.snapshot(panelFilters.now);
  if (history.state?.panelGuard) history.replaceState({ ...history.state, trail }, '');
}
/** Where a step's list was left (F25): its scroll, and the row open in it where it has one. It rides with its step, into the page's
 *  history too where a guard stands for the trail (F25.5). */
export type Place = { scroll: number; open?: string | null };
/** How the step shown was reached: by back (its place comes back) or forward (it starts at its top). */
let reached: 'back' | 'forward' = 'forward';
/** The shown list's place written as its step is left (`keepsPlace`), so its last scroll counts. */
let leaving: (() => void) | null = null;
function leave() {
  const f = leaving;
  leaving = null;
  f?.();
}
/** How the step shown was reached (F25.1). */
export const reachedBy = () => reached;
/** The place the step shown was left at, where it was reached by back; none on a forward step (F25.1, F25.3). */
export const placeOf = (): Place | null => (reached === 'back' ? (trail.at(-1)?.place ?? null) : null);
function keepOn(t: Step, p: Place) {
  t.place = p;
  if (history.state?.panelGuard) history.replaceState({ ...history.state, trail }, '');
}
/** The step shown's place kept. */
export function keepPlace(p: Place) {
  const t = trail.at(-1);
  if (t) keepOn(t, p);
}
/** The step shown, for its list (lib/keepsPlace): its place where it was reached by back, keeping its place, and the place written
 *  once more as it is left. */
export function placeHere() {
  const t = trail.at(-1) ?? null;
  return {
    place: reached === 'back' ? (t?.place ?? null) : null,
    keep: (p: Place) => void (t && keepOn(t, p)),
    leaving: (f: () => void) => {
      leaving = f;
      return () => void (leaving === f && (leaving = null));
    },
  };
}
/** The trail as the panels read it: how many levels, and how the one shown was reached. */
const steps = $state({ n: 0, how: 'view' as Step['how'] });
/** How many levels the panel's history has: Back goes to the one before where there is more than one. */
export const panelDepth = () => steps.n;
/** What the panel views one level below what it views now (its first name), or none: where the viewed was opened from (the record
 *  page's opener, lib/sheet/record `openerOf`). */
export const viewedBelow = (): string | null => (trail.length > 1 ? (trail[trail.length - 2].names[0] ?? null) : null);
/** Whether the panel shows beside the page, and whether it is a page's own beside its list (`split`), both set by App. */
const layout = $state({ beside: false, split: false });
/** Levels of the trail Back leaves alone: a split page's own part, which its page fills again (BACK). */
const floor = () => (layout.beside && layout.split ? 1 : 0);
/** A panel shows beside the page (not over it): the page's search is the one in sight. */
export const panelBeside = () => layout.beside && panel.viewed !== null;
/** A panel covers the page (full screen, over it): the page says nothing about itself meanwhile (decision 0095: a
 *  page's "nothing" over a panel pointed at a list out of sight). */
export const pageCovered = () => !layout.beside && panel.viewed !== null;
export function setBeside(beside: boolean, split = false) {
  if (layout.beside === beside && layout.split === split) return;
  layout.beside = beside;
  layout.split = split;
  guard();
}

/** How the panel itself last came or went (BACK, lib/panelMotion): opened by a view's open, closed by Back or its ✕, and when;
 *  none for anything else (a page gone to, a page's own part, a breadcrumb's page). Read as its motion starts. */
const moved: Moved = { how: null, at: 0 };
export const panelMoved = (): Moved => moved;
function didMove(how: Moved['how']) {
  moved.how = how;
  moved.at = Date.now();
}

/** What follows the address with the panel, in the same step (App's page): a page and its panel change together, never
 *  one drawn without the other (the owner, 2026-10-25: Home from an artist's panel showed the Library's filter and
 *  sort for a moment, the panel closed while the page was still the Library). */
const alongside = new Set<() => void>();
export function followAddress(f: () => void) {
  alongside.add(f);
  return () => void alongside.delete(f);
}

/** The panel as the trail's last level says, in the address too (no step of the page's history). */
function show() {
  const t = trail.at(-1) ?? null;
  const first = t?.names[0] ?? null;
  if (first !== panel.viewed || (t?.names ?? []).join('\n') !== panel.selection.join('\n')) panel.playerTop = false;
  panel.viewed = first;
  if (first === null) panel.shown = null;
  panel.selection = first && !isSingleSubject(first) ? t!.names : [];
  panel.tab = panel.selection.length ? t!.tab : 'tracks';
  steps.n = trail.length;
  steps.how = t?.how ?? 'view';
  filtersHere(t);
  const st = history.state?.panelGuard ? { ...history.state, trail } : history.state;
  history.replaceState(st, '', t ? address(t.names, t.tab) : pageAddress());
  guard();
}

// One step of the page's history (`panelGuard`, the trail with it) stands for the trail while it has a level Back may take: Back
// takes it, and the panel goes back one level (another guard then for the rest), closing at the last; Back to it from a page
// gone to over the panel (its Home) brings the trail back. Beside the page too (BACK): a tablet's Back walks its side panel
// first, as a phone's does. A split page's own part takes none (`floor`); one left is taken back, quietly.
let dropping: (() => void)[] | null = null;
function guard() {
  const want = trail.length > floor();
  const has = !!history.state?.panelGuard;
  if (want && !has) {
    at = key();
    // Over the player's own step (App: the player over everything, which a panel opened from it leaves): in its place,
    // not on it, so the player closing takes no step back over the panel (the owner, 2026-11-03: Go to album from the
    // player closed the album it opened, and showed the page).
    // The search a result was opened from stays on the step it was left on (lib/search/globalSearch rememberSearch), not this
    // one: back to it, as the full player's closing, is to the panel as it was, never the search over it (the owner, testing
    // 0.16.0).
    const { player, search: _search, ...rest } = (history.state ?? {}) as Record<string, unknown>;
    const st = { ...rest, panelGuard: true, trail, pk: at };
    if (player) history.replaceState(st, '', location.href);
    else history.pushState(st, '', location.href);
  }
  else if (!want && has && history.state.overGuard) {
    // A page's own step taken over the guard (a filter's pick, lib/listFilter; global search's Show all, lib/globalSearch): the
    // panel closes on it, in place, the step kept;
    // a key of its own, so Back from it to the guard below is a step the panel sees (the trail comes back, as it was).
    const { panelGuard: _g, trail: _t, overGuard: _o, ...rest } = history.state as Record<string, unknown>;
    at = key();
    history.replaceState({ ...rest, pk: at }, '', location.href);
  }
  else if (!want && has && !dropping) {
    dropping = [];
    history.back();
  }
}
/** `then` once the page's history is settled (a guard being taken back is not immediate). */
function settled(then?: () => void) {
  if (!then) return;
  if (dropping) dropping.push(then);
  else then();
}

/** The address as it is, read into the trail: its view the trail's one level (a reload, a link from outside). */
function fromAddress() {
  const q = query();
  const names = viewable(q.getAll('view').map(labelAddress), () => 'the address');
  const tab = q.get('tab');
  trail = names.length ? [level(names, isTab(tab) ? tab : 'tracks', 'view')] : [];
}

// Each step of the page's history the panel has seen carries its own key (`pk`); one without is a link followed (an
// address set, `location.hash`; others' marks on a step keep the key, a step another module adds copies it). A link's
// view opens as a step of the panel's history (a page's open, the owner 2026-11-02); none closes the panel (Home's
// button, a page that fills its own panel). A step through the page's history (Back, Forward) goes to its page and
// leaves the panel as it is, but for the guard's own (full screen). Each step is taken once (popstate and hashchange
// both come for one).
let seen = 0;
const key = () => `${Date.now().toString(36)}-${++seen}`;
let at: string | null = null;
function onAddress() {
  const pk = history.state?.pk as string | undefined;
  if (pk && pk === at) return;
  if (!pk) {
    at = key();
    history.replaceState({ ...(history.state ?? {}), pk: at }, '', location.href);
    for (const f of alongside) f();
    const q = query();
    const names = viewable(q.getAll('view').map(labelAddress), () => 'a link');
    const tab = isTab(q.get('tab')) ? (q.get('tab') as Tab) : 'tracks';
    const t = trail.at(-1);
    if (!names.length || !t || names.join('\n') !== t.names.join('\n') || tab !== t.tab) leave();
    if (!names.length) trail = [];
    else if (!t || names.join('\n') !== t.names.join('\n') || tab !== t.tab) (trail = [...trail, level(names, tab, 'view', t)]), (reached = 'forward');
    show();
    return;
  }
  at = pk;
  if (dropping) {
    const then = dropping;
    dropping = null;
    show();
    for (const f of then) f();
    return;
  }
  if (!history.state.panelGuard && trail.length > floor()) {
    // Back over the guard: the panel's own Back, to the step before at its place (F25.5 (b)), or the panel closed (BACK).
    leave();
    trail = trail.slice(0, -1);
    reached = 'back';
    if (!trail.length) didMove('close');
    show();
    return;
  }
  // Back to the guard from a page gone to over the panel: the trail comes back, its places with it (F25.5 (c)).
  if (history.state.panelGuard && !trail.length && Array.isArray(history.state.trail)) (trail = history.state.trail), (reached = 'back');
  for (const f of alongside) f();
  show();
}
addEventListener('popstate', onAddress);
addEventListener('hashchange', onAddress);
at = (history.state?.pk as string | undefined) ?? key();
history.replaceState({ ...(history.state ?? {}), pk: at }, '', location.href);
fromAddress();
show();

/** A level onto the trail; the first opens the panel (its motion, BACK). */
function step(asked: string[], tab: Tab, how: Step['how'] = 'view') {
  const names = viewable(asked, opener);
  if (!names.length) return;
  leave();
  if (!trail.length) didMove('open');
  trail = [...trail, level(names, tab, how, trail.at(-1))];
  reached = 'forward';
  show();
}
/** The trail's last level in its place (none: the first). */
function swap(asked: string[], tab: Tab, how: Step['how'] = 'view') {
  const names = viewable(asked, opener);
  if (!names.length) return;
  leave();
  trail = [...trail.slice(0, -1), level(names, tab, how, trail.at(-1))];
  reached = 'forward';
  show();
}

/** Views playlists (one, or a selection), a crate or an album in the panel, on `tab`. A selection changing (ticked in
 *  Select) is in its place; a page's open (viewPlaylist) a step of the panel's history (the owner, 2026-11-02: "Each
 *  page open is a step"), which Back returns from. */
export function viewSelection(names: string[], tab: Tab = 'tracks', how: 'swap' | 'step' = 'swap') {
  panel.mark = null;
  if (!names.length) return closePlaylist();
  const t = isSingleSubject(names[0]) ? 'tracks' : tab;
  panel.playerTop = false;
  if (names.join('\n') === (panel.selection.length ? panel.selection : [panel.viewed]).join('\n') && t === panel.tab) {
    panel.again++;
    return;
  }
  if (how === 'step') step(names, t);
  else swap(names, t);
}

/** Views one playlist (or a crate, or an album) on its Tracks: a step of the panel's history. */
export const viewPlaylist = (name: string) => viewSelection([name], 'tracks', 'step');

/** Views a subject in the place of the one shown, even when nothing was viewed: what a page shows by itself (Settings
 *  opening a part beside its list). */
export function viewInPlace(name: string) {
  panel.playerTop = false;
  swap([name], 'tracks');
}

/** Views a subject over the one viewed, going deeper (an album's artist, an artist's album, as Symfonium's): a step of
 *  its own, which back returns from. With nothing viewed, as viewPlaylist. */
export function viewOver(name: string) {
  panel.mark = null;
  if (!panel.viewed) return viewPlaylist(name);
  panel.playerTop = false;
  if (name === panel.viewed && !panel.selection.length) {
    panel.again++;
    return;
  }
  step([name], 'tracks');
}

/** Views `subject` (an album, a playlist, a crate) over the one viewed, for one of its tracks: its list scrolls to the
 *  track and marks it. */
export function viewFor(subject: string, track: string) {
  const n = (panel.mark?.n ?? 0) + 1;
  viewOver(subject);
  panel.mark = { subject, track, n };
}

/** A set found deep, by what it holds (a record, an artist, a playlist or a crate by its tracks; plans.md 0.19): opened
 *  whole as a track found is, every track `words` match marked and the first scrolled to (lib/reveal), never narrowed to
 *  them. `step`: opened as a page's own list opens it (a step of the panel's history), else over what is viewed. */
export function viewFound(subject: string, words: string, step = false) {
  const n = (panel.mark?.n ?? 0) + 1;
  if (step) viewPlaylist(subject);
  else viewOver(subject);
  panel.mark = { subject, words, n };
}

/** One of the playlists' other views (Info, Export, Repair, Sync: from their menu, decided 2026-10-16). Over their
 *  tracks it is a step of its own, which back returns from (backToTracks); playlists not viewed yet open on it. */
export function openTab(names: string[], tab: Tab) {
  if (names.join('\n') !== panel.selection.join('\n')) return viewSelection(names, tab);
  if (tab === panel.tab) return;
  step(panel.selection, tab, 'tab');
}

/** Back from another view to the tracks: the step it was opened as, or else the tracks in its place. */
export function backToTracks() {
  if (trail.at(-1)?.how === 'tab' && trail.length > 1) return backOne();
  swap(panel.selection, 'tracks');
}

/** Closes what is viewed (✕, Esc): the player shows if something plays, else the panel goes. `then` runs once it
 *  is closed (going Back is not immediate). */
/** Whether what the panel shows was opened on this page, not kept from the one before. Settings, Health, Insights and
 *  Downloads fill their panel on arriving (over a playlist kept viewed from the page before) and whenever it is empty,
 *  but never over what is opened while on them: an artist from the player stays (the owner, 2026-10-24: it closed the
 *  player and opened nothing). */
export const openedHere = () => panel.viewed !== null && panel.viewed !== panel.arrived;
/** `subject` is being opened: asked for, while the panel still holds what it showed (lib/Hold). Its cover shows the
 *  loading sign over it, dimmed (the owner, 2026-10-27). */
export const opening = (subject: string) => panel.viewed === subject && panel.shown !== subject;

/** Home, as the navigation's Home is (a step of its own: Back comes back to what was open); from a full-screen panel,
 *  over the navigation (the owner, 2026-10-24). */
export function goHome() {
  panel.playerTop = false;
  location.hash = hrefOf(HOME);
  // Home's button starts it at its top, from Home itself too (the owner, 2026-10-25); back brings back where it was.
  window.scrollTo(0, 0);
}

/** A sibling picked (a section's name as the picker of its siblings; the owner, 2026-11-01: "Changing siblings should
 *  be history with back", as the Library's types are): the same level, a step of its own that Back returns from. */
export function viewSibling(name: string) {
  viewOver(name);
}
/** Back one level (the panel's back button, a breadcrumb's level above; the owner, 2026-11-01: one rule for every
 *  panel's breadcrumbs, the levels Back walks through): the step before, or the panel closed where it is the first. */
export function backOne() {
  if (trail.length < 2) return closePlaylist();
  leave();
  trail = trail.slice(0, -1);
  reached = 'back';
  show();
}
/** What shows was opened a step deeper (openStep): the level above it is the step before. */
export const isStep = () => steps.how === 'thing' && steps.n > 1;

/** Closes the panel, its whole history with it; `then` once the page's history is settled. */
export function closePlaylist(then?: () => void) {
  panel.playerTop = false;
  leave();
  if (trail.length) didMove('close');
  trail = [];
  reached = 'forward';
  show();
  settled(then);
}

/** A breadcrumb's page (lib/Crumbs, 0.9.3): the panel closed, as its ✕ closes it, and that page shown, wherever the
 *  panel was opened from (the owner, 2026-10-25: breadcrumbs as what global search needs, its results opening anywhere). */
export function upToPage(page: PageId) {
  // Its layer stays over the page until the page gone to shows (lib/navStep), never the page before for a moment.
  if (pageHere() !== page) leaveOnArrival({ layer: true }, false, hrefOf(page));
  closePlaylist(() => {
    if (pageHere() !== page) location.hash = hrefOf(page);
  });
  // A page gone to: no panel's motion (BACK: page to page stays instant).
  didMove(null);
}

/** A renamed playlist stays viewed under its new name. */
export function playlistRenamed(from: string, to: string) {
  if (!panel.selection.includes(from)) return;
  trail = trail.map((t) => ({ ...t, names: t.names.map((x) => (x === from ? to : x)) }));
  show();
}

/** Something deleted, by one rule for a playlist and a crate (the repository audit of 2026-12-10, item 8): its names (`its`)
 *  out of every level of the trail, a level left with none taken out, and with it a level that goes with the one opened over
 *  it (`goesWith`); a level of several playlists stays with the others, a new open of them. The panel on what is left, or
 *  closed where nothing is. */
function subjectDeleted(its: Set<string>, goesWith: (t: Step, over: Step | undefined) => boolean = () => false) {
  const shows = (t: Step | undefined) => !!t?.names.some((n) => its.has(n));
  if (!trail.some(shows)) return;
  const rest = trail
    .filter((t, i) => !goesWith(t, trail[i + 1]))
    .map((t) => (shows(t) ? level(t.names.filter((n) => !its.has(n)), t.tab, t.how) : t))
    .filter((t) => t.names.length);
  if (!rest.length) return closePlaylist();
  const top = rest.at(-1) !== trail.at(-1);
  if (top) leave();
  trail = rest;
  if (top) reached = 'back';
  show();
}

/** A deleted playlist leaves every level of the trail showing it (subjectDeleted). */
export function playlistDeleted(id: string) {
  subjectDeleted(new Set([id]));
}

/** A crate deleted (0.18.12): every level of the trail showing it (its view, its edit mode, lib/crates' `crate:` and
 *  `crate-edit:`) taken out, with the builder it was saved from (0.19.2: `crate-new` right under one of its views, its draft
 *  gone at the save). */
export function crateDeleted(id: string) {
  const its = new Set([`crate:${id}`, `crate-edit:${id}`]);
  subjectDeleted(its, (t, over) => t.names.includes('crate-new') && !!over?.names.some((n) => its.has(n)));
}

/** A record the server answers under another id than asked: an old link opened through the map kept at the migration, as
 *  a move no longer changes an id. It stays viewed as itself there. */
export function albumMoved(source: string, from: string, to: string) {
  if (panel.viewed !== albumSubject(source, from)) return;
  const [was, now] = [albumSubject(source, from), albumSubject(source, to)];
  trail = trail.map((t) => ({ ...t, names: t.names.map((x) => (x === was ? now : x)) }));
  show();
}

/** An artist opened by name whom the server named (W10, lib/artistIds `movedTo`): their page and their tracks' stay viewed as
 *  them, by their id, in every level of the panel's history, so a namesake added later never takes their place. */
export function artistMoved(source: string, from: string, to: string) {
  const moved = new Map([false, true].map((tracks) => [artistSubject(source, from, tracks), artistSubject(source, to, tracks)]));
  if (!panel.viewed || !moved.has(panel.viewed)) return;
  trail = trail.map((t) => ({ ...t, names: t.names.map((x) => moved.get(x) ?? x) }));
  show();
}

/** Cratarr's own artist joined into another (SCENARIOS-DC3 LVA.3, told by the one cache, lib/cache.svelte): their page and their
 *  tracks' re-keyed to the one they went into in every level of the panel's history, viewed or not, and so in the address. */
export function artistJoined(from: string, to: string) {
  const moved = new Map([false, true].map((tracks) => [artistSubject('cratarr', from, tracks), artistSubject('cratarr', to, tracks)]));
  if (!trail.some((t) => t.names.some((x) => moved.has(x)))) return;
  trail = trail.map((t) => ({ ...t, names: t.names.map((x) => moved.get(x) ?? x) }));
  show();
}

/** A label joined into another (SCENARIOS-DC3 LVA.3's label row, MATCH.8 (e); told by the one cache, lib/cache.svelte): its page
 *  re-keyed to the one it went into in every level of the panel's history, viewed or not, and so in the address. */
export function labelJoined(from: string, to: string) {
  const was = `${LABEL}${from}`;
  if (!trail.some((t) => t.names.includes(was))) return;
  trail = trail.map((t) => ({ ...t, names: t.names.map((x) => (x === was ? `${LABEL}${to}` : x)) }));
  show();
}

/** A record gone with its last copy (lib/albums `copiesGone` says which): back one level from it, not every level, what
 *  it was opened over staying. While a copy is left it stays open. */
export function albumGone(source: string, id: string) {
  if (panel.viewed === albumSubject(source, id)) backOne();
}

/** The pages of music, whose panels show the same kinds of things (the owner, 2026-11-02): between them a locked panel
 *  stays, an unlocked one closes. */
const MUSIC_PAGES: readonly PageId[] = ['home', 'crates', 'playlists', 'library', 'discover'];
/** A page's link that keeps what is viewed viewed. A part of the settings is the Settings page's own, Insights' panel
 *  Insights': they stay there. Beside the page, from one page of music to another, only while the panel is locked
 *  (prefs.panelLocked); a link to the page that shows keeps it. */
export const keepViewed = (page: PageId) => {
  const here = pageHere();
  const leaves = layout.beside && !prefs.panelLocked && page !== here && MUSIC_PAGES.includes(page) && MUSIC_PAGES.includes(here);
  const kept = panel.viewed && !leaves && ![SETTINGS, HEALTH, INSIGHTS, REQUESTS, DOWNLOADS].some((p) => panel.viewed!.startsWith(p));
  if (!kept) return hrefOf(page);
  // The panel's words only: the page left keeps its own (the Library's composer is no word of Crates').
  const w = wordsIn();
  return addressOf(page, { view: w.getAll('view'), tab: w.get('tab') });
};
