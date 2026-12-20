// The permanent crates and their sizes (decision 0024), for the Crates page and the crate viewed in the panel. Asked for
// when looked at, and again when the playlists change (sorting a track into one shrinks Unlisted).
import { untrack } from 'svelte';
import { albumCoverUrl, createCrate, crateImageUrl, deleteCrate, updateCrate, getCrate, getCrates, leaveOutOfCrate, type Excluding, removeCrateImage, setCrateFavouriteAlbums, setCrateFavourites, setCrateImage, type Condition, type Crate, type CrateFavourites } from './api';
import { whenChanged } from './dataChanged';
import { whenReadsMove } from './deviceIndex.svelte';
import { noteChange } from './lastChange.svelte';
import { port } from './player/port.svelte';
import { dropFromQueue, local } from './localPlayer.svelte';
import { shownPlaylists } from './output.svelte';
import { pickOf, playCollection } from './play.svelte';
import { hiddenLibraries } from './listFilter.svelte';
import { prefs } from './prefs.svelte';
import { crateDeleted, viewOver } from './panel.svelte';
import { toast } from './toast.svelte';
import { openRadio } from './radioAsk.svelte';
import { withUndo } from './undo.svelte';
import { errorWords } from './said';

export const crates = $state<{ list: Crate[] | null; error: string | null }>({ list: null, error: null });

// What a page showed came from the other place.
whenReadsMove.add(() => void (crates.list && loadCrates()));
// What a crate's covers and counts need came back (0.19.9 fix 10: a crate that leaves favourites out, made before they were read,
// showed bare until opened again): read again, once the list was read at all.
whenChanged(['crates'], () => void (crates.list && loadCrates()));

// The list reads its own writes, and the newest answer wins (0.18.12; on 12-06 a list answered in 5.3 s landed after a save's own,
// and the new crate showed its id with no Edit). `ours`: each crate this page saved (its entry) or deleted (null), put in every
// list until a list says it as written: a list from before the write, this device's copy among them, does not know it yet.
const ours = new Map<string, Crate | null>();
/** A list with this page's own writes in it, those a list now says forgotten. */
function withOurs(list: Crate[]): Crate[] {
  let out = list;
  for (const [id, mine] of ours) {
    const there = out.find((c) => c.id === id);
    if (mine === null) {
      if (there) out = out.filter((c) => c.id !== id);
      else ours.delete(id);
    } else if (there && there.name === mine.name) ours.delete(id);
    else out = there ? out.map((c) => (c.id === id ? { ...c, name: mine.name } : c)) : [...out, mine];
  }
  return out;
}
/** A write of this page's, in the list at once. */
function wrote(id: string, mine: Crate | null) {
  ours.set(id, mine);
  if (crates.list) crates.list = withOurs(crates.list);
}
let asked = 0;
let shown = 0;
export async function loadCrates() {
  const n = ++asked;
  try {
    const list = await getCrates(prefs.source || undefined, hiddenLibraries());
    // An answer older than the one shown says nothing newer.
    if (n < shown) return;
    shown = n;
    // A tap still on its way to the server keeps showing.
    crates.list = withOurs(list).map((c) => ({
      ...c,
      ...(c.id in pending ? { favourites: pending[c.id] } : {}),
      ...(c.id in pendingAlbums ? { favourite_albums: pendingAlbums[c.id] } : {}),
    }));
    crates.error = null;
  } catch (e) {
    if (n < shown) return;
    crates.error = errorWords(e, "The crates couldn't be read.");
  }
}

// The favourites toggle, one setting per crate, kept on the server (decision 0024, amended): a crate not set yet
// takes them all (the owner, 2026-11-07). A tap shows at once; the setting follows to the server.
const pending: Record<string, CrateFavourites> = {};
let saving: Promise<unknown> = Promise.resolve();
export const favouritesOf = (id: string): CrateFavourites => crates.list?.find((c) => c.id === id)?.favourites ?? 'all';
/** Resolves when every tap so far (on either toggle) is on the server (Make playlist reads the settings there). */
export const favouritesSaved = () => saving;
/** How each setting shows, on the panel's toggle and the Crates page's rows: a variation on the heart. */
export const FAVOURITES = {
  all: { icon: 'heart', label: 'All tracks', filled: false },
  only: { icon: 'heart', label: 'Only favourites', filled: true },
  none: { icon: 'heartOff', label: 'No favourites', filled: false },
} as const;
const NEXT: Record<CrateFavourites, CrateFavourites> = { none: 'only', only: 'all', all: 'none' };
/** A tap on the toggle: No favourites, Only favourites, All tracks, and round again. */
export const cycleFavourites = (id: string) => setFavourites(id, (was) => NEXT[was]);
/** The toggle set (`to` from what it was), shown at once, saved after; a failure puts it back. Its chip's ✕ in the
 *  popover of a crate left empty (decision 0095) sets it to All. */
export function setFavourites(id: string, to: (was: CrateFavourites) => CrateFavourites) {
  const c = crates.list?.find((x) => x.id === id);
  if (!c) return;
  const was = c.favourites;
  const next = to(was);
  noteChange('favourites');
  c.favourites = pending[id] = next;
  saving = saving.then(() =>
    setCrateFavourites(id, next).then(
      ({ undo }) => {
        if (pending[id] !== next) return;
        delete pending[id];
        saved(next, FAVOURITES, undo);
      },
      (e) => {
        if (pending[id] !== next) return;
        delete pending[id];
        const shown = crates.list?.find((x) => x.id === id);
        if (shown) shown.favourites = was;
        toast.fail(e, "The crate's setting wasn't saved");
      },
    ),
  );
}

// The favourite albums toggle (decision 0024, amended 2026-10-19), beside the favourites one and as it is: one setting
// per crate on the server, a tap shown at once. A crate not set yet shows all albums. Its sizes are counted with it as
// set, so the crates are read again once a tap is saved.
const pendingAlbums: Record<string, CrateFavourites> = {};
export const favouriteAlbumsOf = (id: string): CrateFavourites => crates.list?.find((c) => c.id === id)?.favourite_albums ?? 'all';
/** How each setting shows: a variation on the album's disc. */
export const FAVOURITE_ALBUMS = {
  all: { icon: 'disc', label: 'All albums', filled: false },
  only: { icon: 'disc', label: 'Only favourite albums', filled: true },
  none: { icon: 'albumsOff', label: 'No favourite albums', filled: false },
} as const;
/** A tap on the albums toggle: No favourite albums, Only favourite albums, All albums, and round again. */
export const cycleFavouriteAlbums = (id: string) => setFavouriteAlbums(id, (was) => NEXT[was]);
/** The favourite albums toggle set, as setFavourites. */
export function setFavouriteAlbums(id: string, to: (was: CrateFavourites) => CrateFavourites) {
  const c = crates.list?.find((x) => x.id === id);
  if (!c) return;
  const was = c.favourite_albums ?? 'all';
  const next = to(was);
  noteChange('favourite_albums');
  c.favourite_albums = pendingAlbums[id] = next;
  saving = saving.then(() =>
    setCrateFavouriteAlbums(id, next).then(
      ({ undo }) => {
        if (pendingAlbums[id] !== next) return;
        delete pendingAlbums[id];
        loadCrates();
        saved(next, FAVOURITE_ALBUMS, undo);
      },
      (e) => {
        if (pendingAlbums[id] !== next) return;
        delete pendingAlbums[id];
        const shown = crates.list?.find((x) => x.id === id);
        if (shown) shown.favourite_albums = was;
        toast.fail(e, "The crate's setting wasn't saved");
      },
    ),
  );
}

/** An own crate's toggle saved as the crate is (its Favourite or Favourite album condition, one truth): its Undo, the
 *  crates read again after it (sizes, the toggle as it then is). A built-in's has none: a tap again. */
function saved(to: CrateFavourites, shown: Record<CrateFavourites, { label: string }>, undo: string | null | undefined) {
  if (!undo) return;
  loadCrates();
  withUndo(`${shown[to].label}.`, [undo], { after: () => loadCrates() });
}

/** A crate's id in the panel's address (`?view=crate:unlisted`), and back. */
export const CRATE = 'crate:';
export const crateOf = (viewed: string | null) => (viewed?.startsWith(CRATE) ? viewed.slice(CRATE.length) : null);

/** The builder (decision 0024, the panel's third mode): `?view=crate-new`, or `?view=crate-edit:<id>` for one's own crate.
 *  `{ id: null }` is a new crate. */
export const NEW_CRATE = 'crate-new';
export const EDIT_CRATE = 'crate-edit:';
export const builderOf = (viewed: string | null): { id: string | null } | null =>
  viewed === NEW_CRATE ? { id: null } : viewed?.startsWith(EDIT_CRATE) ? { id: viewed.slice(EDIT_CRATE.length) } : null;

/** A crate being made or changed, kept under its own address until Save or Cancel (it survives the player over it, a
 *  page change and a reload), on the account with the other preferences (lib/accountPrefs). */
/** `names`: the server's for the ids its conditions hold (0.13, decision 0088). A crate grabbed (0.13, lib/quickCrates):
 *  `sentence` its terms as they were read, `words` words still to read into it. */
export type CrateDraft = {
  name: string;
  conditions: Condition[];
  names?: Record<string, import('./quickCrate').Named>;
  sentence?: { chips: import('./quickCrate').Chip[]; min: number; modes: import('./quickCrate').Modes };
  words?: string;
  /** Its library rows, the libraries it leaves out (SCENARIOS-DC1b CU20.1): a draft keeps them too, none where none are left out.
   *  Required (0.18.12): the editor binds them, and an undefined one threw before it showed. */
  off: string[];
  /** The rev its editor read (`CrateHead.rev`, SCENARIOS-CS CS1): its save says it. None for a new crate. */
  rev?: number;
};
/** A crate's definition as its editor's draft, with the rev it was read at (SCENARIOS-CS CS1). */
export const draftOf = (c: { name: string; conditions: Condition[]; off?: string[]; names?: CrateDraft['names']; rev?: number }): CrateDraft => ({
  name: c.name,
  conditions: c.conditions,
  off: c.off ?? [],
  names: c.names ?? {},
  rev: c.rev,
});
/** A kept draft the editor goes on with (SCENARIOS-CS CS3): any of a new crate; one of an existing crate only with the rev its
 *  editor read, else the crate is opened as it stands. */
export const resumable = (id: string | null, kept: CrateDraft | null): CrateDraft | null => (id && kept?.rev === undefined ? null : kept);
/** What defines a crate: a draft's, or a save's on its way (read only). */
type Definition = { name: string; conditions: readonly Condition[]; off?: readonly string[] };
/** Two drafts that define one crate (0.19.9 fix 13): its name, its conditions, its rows left out in any order; never its rev. */
export const sameDefinition = (a: Definition, b: Definition) =>
  a.name.trim() === b.name.trim() &&
  JSON.stringify(a.conditions) === JSON.stringify(b.conditions) &&
  JSON.stringify([...(a.off ?? [])].sort()) === JSON.stringify([...(b.off ?? [])].sort());
/** A kept draft the crate has gone past (0.19.9 fix 13): read at a rev other than the crate's own now. Its save would be refused
 *  at every try, so it is never resumed. A new crate's has none to go past. */
export const staleKept = (kept: CrateDraft, rev: number) => kept.rev !== undefined && kept.rev !== rev;
/** A crate's save refused as changed meanwhile (0.19.9 fix 13): the crate read again. `saved` where it already is what the
 *  draft says (two saves of it at once, the other one passed); `fresh`, the crate as it now is, at its rev, for the editor. */
export async function afterRefused(id: string, draft: CrateDraft): Promise<{ saved: boolean; fresh: CrateDraft }> {
  const fresh = draftOf(await getCrate(id));
  return { saved: sameDefinition(fresh, draft), fresh };
}
const draftKey = (id: string | null) => id ?? 'new';
// Each account's own, as the rest of its preferences here (lib/prefs' PERSONAL, decision 0101), hidden while another is
// signed in. The builder reads and keeps its draft inside its effects: untracked, as a draft kept, here or from the
// account, is no reason to start the builder over or to keep it again.
export function keptDraft(id: string | null): CrateDraft | null {
  const kept = untrack(() => prefs.crateDrafts[draftKey(id)]);
  // One kept before its libraries were (or by a start that said none): none left out.
  return kept ? { ...$state.snapshot(kept), off: $state.snapshot(kept).off ?? [] } : null;
}
export function keepDraft(id: string | null, draft: CrateDraft) {
  untrack(() => (prefs.crateDrafts = { ...prefs.crateDrafts, [draftKey(id)]: draft }));
}
export function forgetDraft(id: string | null) {
  untrack(() => {
    const { [draftKey(id)]: _, ...rest } = prefs.crateDrafts;
    prefs.crateDrafts = rest;
  });
}
/** A crate's name, or null while it is not known yet (the crates not read, a Sounds like crate's name not asked):
 *  a header shows nothing rather than its id first. */
/** Home's shelves as crates (the server's `home:new`, `home:graves`; the owner, 2026-10-24): their › open them. */
export const HOME_CRATES: Record<string, string> = { 'home:new': 'New for you', 'home:graves': 'Grave digging' };
export const homeCrate = (id: string | null) => !!id && id in HOME_CRATES;
/** The libraries a crate's request leaves out (the owner, 2026-11-02: "Only what's switched on": every number, list,
 *  Play, download, playlist and radio pick from the libraries switched on). Every crate alike: Home's two are ordinary crates
 *  (SCENARIOS-DC1b CU20.3, T-DC1b-25; their 2026-11-02 exception went with the server's). */
export const withoutFor = (_id?: string | null) => hiddenLibraries();
export const crateNameKnown = (id: string): string | null =>
  HOME_CRATES[id] ??
  crates.list?.find((c) => c.id === id)?.name ?? wordOf(id)?.word ?? likeNames[id] ?? null;
export const crateName = (id: string) => crateNameKnown(id) ?? id;

// A crate's picture (decided 2026-10-16): its own, else its albums' covers (four as a mosaic, else the first), on its
// card and over it in the panel. Its own is read again after a change (a new address).
const imageRounds = $state<Record<string, number>>({});
/** `own`: false leaves its own picture out (edit mode, about to remove it). */
export function crateArt(id: string, own = true): string[] {
  const c = crates.list?.find((x) => x.id === id);
  if (!c) return [];
  if (own && c.image) return [crateImageUrl(id, imageRounds[id] ?? 0)];
  const covers = (c.stats?.covers ?? []).map((x) => albumCoverUrl(x.source, x.album_id));
  return covers.length >= 4 ? covers.slice(0, 4) : covers.slice(0, 1);
}
/** Sets a crate's own picture (`file`), or removes it (`null`). */
export async function setCrateArt(id: string, file: Blob | null) {
  if (file) await setCrateImage(id, file);
  else await removeCrateImage(id);
  imageRounds[id] = Date.now();
  const c = crates.list?.find((x) => x.id === id);
  if (c) c.image = !!file;
}

/** A genre in the panel: a crate of that one genre, made by the server when asked for (`crate:genre:<name>`), never
 *  saved; reached from a track's menu and from the genres shown on top of a list. */
export const GENRE = 'genre:';
export const genreOf = (crate: string | null) => (crate?.startsWith(GENRE) ? crate.slice(GENRE.length) : null);
export const viewGenre = (name: string) => viewOver(CRATE + GENRE + name);
/** A word's crate (0.9.7, the harvest: the owner, 2026-10-26): as a genre's, for each kind of word (`crate:style:<w>`,
 *  `crate:mood:<w>`, `crate:tag:<w>`, and 0.11's `crate:label:<w>`), the server's crates::genre_crate making them all;
 *  found by the global search. */
export const WORD_KINDS = ['genre', 'style', 'mood', 'tag', 'label'] as const;
export type WordKind = (typeof WORD_KINDS)[number];
export const WORD_LABEL: Record<WordKind, string> = { genre: 'Genre', style: 'Style', mood: 'Mood', tag: 'Tag', label: 'Label' };
export function wordOf(crate: string | null): { kind: WordKind; word: string } | null {
  if (!crate) return null;
  for (const kind of WORD_KINDS) if (crate.startsWith(`${kind}:`)) return { kind, word: crate.slice(kind.length + 1) };
  return null;
}

/** A track or an album in the panel as a crate of what sounds like it (the owner, 2026-10-23: "just like genre"),
 *  made by the server when asked for (`crate:like:<id>`), never saved; reached from the track's or the album's menu. */
export const LIKE = 'like:';
export const likeOf = (crate: string | null) => (crate?.startsWith(LIKE) ? crate.slice(LIKE.length) : null);
/** How many such a crate holds when its curve is not moved (the server's crates::LIKE_COUNT). */
export const LIKE_COUNT = 200;
/** A Sounds like crate's seed (a song's or an album's id) and how many it holds (`like:<item>@<count>`). */
export function likeParts(crate: string | null): { item: string; count: number } | null {
  const rest = likeOf(crate);
  if (rest === null) return null;
  const at = rest.lastIndexOf('@');
  const n = at > 0 ? Number(rest.slice(at + 1)) : NaN;
  return Number.isFinite(n) ? { item: rest.slice(0, at), count: n } : { item: rest, count: LIKE_COUNT };
}
/** Their names, as the server gives them ("Sounds like …"), by crate id. */
const likeNames = $state<Record<string, string>>({});
/** A Sounds like crate's name as the server gave it (its view reads the crate). */
export const nameLike = (crate: string, name: string) => (likeNames[crate] = name);
export function viewLike(id: string, count = LIKE_COUNT) {
  const crate = LIKE + id + (count === LIKE_COUNT ? '' : `@${count}`);
  viewOver(CRATE + crate);
  if (!likeNames[crate]) getCrate(crate).then((d) => (likeNames[crate] = d.name)).catch(() => {});
}
/** A crate the server makes from a seed (a genre, a track, an album): the library's, never one's own. */
export const seeded = (crate: string | null) => wordOf(crate) !== null || likeOf(crate) !== null || homeCrate(crate);

/** A new crate, named in the name sheet (as a new playlist is): the builder opens on a fresh draft of that name, saved
 *  only with its Save (a crate without conditions would hold the whole library). `conditions`: what it starts from (a
 *  genre's own, from the genre's view). */
export function startCrate(name: string, conditions: Condition[] = [], more: Partial<Omit<CrateDraft, 'name' | 'conditions'>> = {}) {
  keepDraft(null, { name, conditions, off: [], ...more });
  viewOver(NEW_CRATE);
}

// A crate's Play and Shuffle, Play next and Add to queue (its card's picture, its panel, its menu: decision 0058's
// lib/CrateMenu): the server picks the tracks from the whole crate as its two toggles let them through (lib/play.svelte.ts;
// the owner, 2026-10-23: Unlisted's 10,000 and more played the same few each time, the panel's first page; a queue holds
// 500 at most). Shuffle: 500 drawn from all of it, mixed (all of it when it is that small); Play: its first 500.
export const shuffleCrate = (id: string, name: string) => playCollection({ kind: 'crate', id }, 'shuffle', name);
export const playCrate = (id: string, name: string, mode: 'play' | 'next' | 'last') => playCollection({ kind: 'crate', id }, mode, name);
/** Start radio from a crate (decision 0036): the radio sheet (decision 0094 #5), only its tracks or like it, seeded with
 *  up to 300 of its tracks drawn from all of it. */
export function crateRadio(id: string, name: string) {
  openRadio({
    name,
    kind: 'crate',
    within: { kind: 'crate', id, ...(withoutFor(id) ? { without: withoutFor(id) } : {}) },
    seed: async () => (await pickOf({ kind: 'crate', id }, 'shuffle', 'cratarr')).tracks.slice(0, 300).map((t) => t.id),
  });
}
/** One's own crate saved (a new one: `id` null), with its rows (SCENARIOS-DC1b CU20.1) and the rev its editor read (SCENARIOS-CS
 *  CS1): in the list at once, the list read after. One save of a crate at a time (0.19.9 fix 13): asked again with the same
 *  definition while one is on its way, that one's answer (two at once, the second was refused as changed meanwhile by the
 *  first); with another, it goes after that one, on the crate it saved at the rev it made (this page's own change, never
 *  another's), so the later edit is never dropped (CS10). */
export function saveOwnCrate(id: string | null, name: string, conditions: Condition[], off: readonly string[], rev?: number) {
  const key = id ?? `new\0${name}`;
  const going = cratesSaving.get(key);
  const def = { name, conditions, off };
  if (going && sameDefinition(going.def, def)) return going.save;
  const save: Saving['save'] = (async () => {
    const prev = going && (await going.save.catch(() => null));
    if (!prev) return saveOnce(id, name, conditions, off, rev);
    // An edit's answer (the generated CrateSaved) says the rev it made; a new crate's says none: the one it made read back.
    const at = 'rev' in prev && typeof prev.rev === 'number' ? prev.rev : (await getCrate(prev.id)).rev;
    return saveOnce(prev.id, name, conditions, off, at);
  })().finally(() => {
    if (cratesSaving.get(key)?.save === save) cratesSaving.delete(key);
  });
  cratesSaving.set(key, { def, save });
  return save;
}
type Saving = { def: Definition; save: ReturnType<typeof saveOnce> };
const cratesSaving = new Map<string, Saving>();
async function saveOnce(id: string | null, name: string, conditions: Condition[], off: readonly string[], rev?: number) {
  const saved = id ? await updateCrate(id, name, conditions, off, rev) : await createCrate(name, conditions, off);
  const was = crates.list?.find((c) => c.id === saved.id);
  wrote(saved.id, was ? { ...was, name } : { id: saved.id, name, favourites: 'all', favourite_albums: 'all', left_out: 0, counts: { all: null, only: null, none: null }, permanent: false, image: false });
  await loadCrates();
  return saved;
}

/** One's own crate deleted, Undo bringing it back. */
export async function deleteOwnCrate(id: string) {
  const name = crateName(id);
  const { undo } = await deleteCrate(id);
  // Out of the list at once, every view of it closed (0.18.12: as a playlist's delete), its draft forgotten; Undo brings it back.
  wrote(id, null);
  crateDeleted(id);
  forgetDraft(id);
  withUndo(`Deleted ${name}.`, [undo], {
    after: () => {
      ours.delete(id);
      void loadCrates();
    },
  });
  await loadCrates();
}

/** An Exclude in the heart's sheet (lib/HeartSheet). */
export type ExcludeEntry = { label: string; icon: 'crateOut'; run: () => void };

/** The playing track's crate Excludes, for the players' hearts (the full player's and the mini player's; not the Queue
 *  sheet's): from the crate the queue came from, the track or its album, for the crate's own tracks. */
export function playingCrateOuts(): ExcludeEntry[] {
  const c = queueCrate();
  const t = local.queue[local.index];
  if (!c || !t || t.lane) return [];
  const name = crateName(c);
  const fail = (e: unknown) => toast.fail(e, "It wasn't excluded");
  const album = t.album_id;
  return [
    { label: `Exclude from ${name}`, icon: 'crateOut', run: () => void leaveOut(c, t.source, { ids: [t.id] }).catch(fail) },
    ...(album ? [{ label: `Exclude album from ${name}`, icon: 'crateOut' as const, run: () => void leaveOut(c, t.source, { albums: [album] }).catch(fail) }] : []),
  ];
}

/** The crate the queue playing here came from, by the queue's name (a playlist of the same name wins): the Queue
 *  sheet's chip, and Remove from it in the full player's menu. */
export function queueCrate(from: string | null = port().queue()?.from ?? null): string | null {
  if (!from || shownPlaylists().some((p) => p.id === from)) return null;
  return crates.list?.find((c) => c.name === from)?.id ?? null;
}

// A crate's exclusions (decision 0024, amended 2026-10-19; the owner's word: "exclude, not remove"): tracks, or a
// track's whole album, from its panel (a swipe left, a track's menu) or the full player (its menu, a long press on its
// heart) while a queue it started plays; not from the Queue sheet (the owner: "It makes no sense to have the button
// there"). It leaves them out whatever its conditions and toggles say; Undo puts them back (the owner: "Undo toast",
// the one notice of its kind). Its sizes are read again.
export async function leaveOut(id: string, source: string, what: Excluding) {
  const name = crateName(id);
  const { undo } = await leaveOutOfCrate(id, source, what);
  // Out of the crate, out of the queue it started too (the owner: "it leaves the queue too"), its own tracks only (not
  // those added by hand, by Radio or by Autoplay); Undo puts them back in the crate only.
  if (queueCrate() === id)
    dropFromQueue((t) => !t.lane && t.source === source && (!!what.ids?.includes(t.id) || (!!t.album_id && !!what.albums?.includes(t.album_id))));
  withUndo(`Excluded from ${name}.`, [undo], { after: () => loadCrates() });
  await loadCrates();
}
