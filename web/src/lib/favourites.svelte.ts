// The hearts on lists' rows (Finamp's, decision 0023): which tracks are favourites, as last asked in one request per
// list, and the long-press that flips one. Shared by the queue sheet and the playlist view.
import { batchFavorite, missingCall } from './api';
import { trackSteps } from './progress.svelte';
import { artistFavorite, getFavoriteAlbums, getFavoriteArtists, getFavorites, setArtistFavorite, getPlaylistFavorites, setPlaylistFavorite, setTrackFavorite } from './api';
import { favouriteOf } from './changeLog';
import { on } from './events.svelte';
import { prefs } from './prefs.svelte';
import { toast } from './toast.svelte';
import { Said } from './said';

/** `source/id` → favourite. */
const favs = $state<Record<string, boolean>>({});
const k = (source: string, id: string) => `${source}/${id}`;

export const isFavorite = (source: string, id: string) => favs[k(source, id)] ?? false;

export function setFavorite(source: string, id: string, on: boolean) {
  favs[k(source, id)] = on;
}

/** Asks which of these tracks are favourites; the hearts stay as they were when the server cannot tell. */
export async function loadFavorites(source: string, ids: string[]) {
  if (!ids.length) return;
  try {
    const found = await getFavorites(source, ids);
    for (const [id, on] of Object.entries(found)) favs[k(source, id)] = on;
  } catch {
    /* as they were */
  }
}

// Albums' hearts: a server's whole list at once (an album's star, the one Subsonic apps give it), in the same map as
// the tracks' (an album's id is not a track's). The last list per server, so an album no longer on it loses its heart.
const albumLists: Record<string, Set<string>> = {};
const albumAsks: Record<string, Promise<boolean>> = {};
/** The servers whose favourite albums have been asked for (answered or not): until then a Favourites filter waits. */
const albumFavsAsked = $state<Record<string, boolean>>({});
export const albumFavoritesKnown = (source: string) => source === 'device' || !!albumFavsAsked[source];

/** Asks for a server's favourite albums (one request at a time per server); `ids`: albums to say about either way.
 *  False when the server cannot tell; the hearts stay as they were. */
export function loadAlbumFavorites(source: string, ids: string[] = []): Promise<boolean> {
  // The device's own music (local mode, decision 0052) has no hearts.
  if (source === 'device') return Promise.resolve(false);
  albumAsks[source] ??= getFavoriteAlbums(source)
    .then((list) => {
      const now = new Set(list);
      for (const id of albumLists[source] ?? []) if (!now.has(id)) favs[k(source, id)] = false;
      for (const id of now) favs[k(source, id)] = true;
      albumLists[source] = now;
      return true;
    })
    .catch(() => false)
    .finally(() => {
      delete albumAsks[source];
      albumFavsAsked[source] = true;
    });
  return albumAsks[source].then((ok) => {
    if (ok) for (const id of ids) favs[k(source, id)] = albumLists[source].has(id);
    return ok;
  });
}

// Artists' hearts: a server's whole list at once, by name (the Library's Artists, Favourites only; the owner,
// 2026-10-28: the filter whole on every view). Not known (not asked, or the server cannot tell): null.
const artistLists = $state<Record<string, Set<string> | null>>({});
const artistAsks: Record<string, Promise<boolean>> = {};
const artistKey = (name: string) => name.toLocaleLowerCase();
/** Whether a server's favourite artists have been asked for (answered or not). */
export const artistFavoritesKnown = (source: string) => source === 'device' || source in artistLists;
export const isFavoriteArtist = (source: string, name: string) => !!artistLists[source]?.has(artistKey(name));
/** Asks for a server's favourite artists, once at a time; false when it cannot tell. */
export function loadArtistFavorites(source: string): Promise<boolean> {
  if (source === 'device') return Promise.resolve(false);
  artistAsks[source] ??= getFavoriteArtists(source)
    .then((list) => ((artistLists[source] = new Set(list.map(artistKey))), true))
    .catch(() => ((artistLists[source] = null), false))
    .finally(() => delete artistAsks[source]);
  return artistAsks[source];
}

// Artists' hearts by their id (SCENARIOS-DC3 LVA.2: "the heart is live"): what the page last heard of each, a read's answer or the
// live channel's `favourite` of kind `artist`, so the artist's page, a record's chip and the player's heart of one artist show one
// heart, changed on another device without a reload. Unheard: undefined, the reader's own read stands.
const artistHearts = $state<Record<string, boolean>>({});
/** The heart of the artist with this id as last heard; undefined while nothing was. */
export const artistHeartOf = (source: string, id: string): boolean | undefined => artistHearts[k(source, id)];
/** A heart read or set (by the artist's id): what every heart of them shows from now. */
export function keepArtistHeart(source: string, id: string | null | undefined, on: boolean | null | undefined) {
  if (id && typeof on === 'boolean') artistHearts[k(source, id)] = on;
}

/** An artist's heart set: on the server (by their id where it is known, W10), then in the list here (a Favourites only filter
 *  follows it at once), and by their id for every heart of them. */
export async function setArtistHeart(source: string, name: string, on: boolean, id?: string | null) {
  const r = await setArtistFavorite(source, id ?? name, on);
  keepArtistHeart(source, id, r.favorite);
  const l = artistLists[source];
  if (l) {
    const now = new Set(l);
    if (r.favorite) now.add(artistKey(name));
    else now.delete(artistKey(name));
    artistLists[source] = now;
  }
  return r;
}

// Playlists' hearts (Finamp's, decision 0023): which playlists are favourites, asked for once; a change shows at once.
const playlistFavs = $state<Record<string, boolean>>({});
let playlistFavsAsked = false;
/** Answered (or refused): until then a Favourites filter waits rather than showing none. */
const playlistFavsIn = $state({ known: false });
export const playlistFavoritesKnown = () => playlistFavsIn.known;

export const isPlaylistFavorite = (name: string) => playlistFavs[name] ?? false;

export async function loadPlaylistFavorites() {
  if (playlistFavsAsked) return;
  playlistFavsAsked = true;
  try {
    Object.assign(playlistFavs, await getPlaylistFavorites(prefs.source || undefined));
  } catch {
    playlistFavsAsked = false;
  }
  playlistFavsIn.known = true;
}

/** Makes a playlist a favourite or not (every copy the server has of it). */
export async function togglePlaylistFavorite(name: string) {
  const on = !isPlaylistFavorite(name);
  playlistFavs[name] = on;
  navigator.vibrate?.(8);
  try {
    await setPlaylistFavorite(name, on, prefs.source || undefined);
  } catch (e) {
    playlistFavs[name] = !on;
    toast.fail(e, "The favourite didn't change");
  }
}

/** Several playlists at once (the selection's ⋮): all favourites, or none. */
export async function setPlaylistFavorites(names: string[], on: boolean) {
  const was = names.map((n) => [n, isPlaylistFavorite(n)] as const);
  for (const n of names) playlistFavs[n] = on;
  navigator.vibrate?.(8);
  try {
    const changing = was.filter(([, before]) => before !== on);
    // One call where the server has it (0.9.4); else one by one.
    try {
      const r = await batchFavorite(changing.map(([n]) => n), on, prefs.source || undefined);
      if (r.failed.length) throw new Said(r.failed[0].error);
      return;
    } catch (e) {
      if (!missingCall(e)) throw e;
    }
    await trackSteps(changing.length, async (done) => {
      for (const [n] of changing) {
        await setPlaylistFavorite(n, on, prefs.source || undefined);
        done();
      }
    });
  } catch (e) {
    for (const [n, before] of was) playlistFavs[n] = before;
    toast.fail(e, "The favourites didn't change");
  }
}

/** A renamed playlist keeps its heart (the server's copies follow the new name). */
export function playlistFavoriteRenamed(from: string, to: string) {
  if (!(from in playlistFavs)) return;
  playlistFavs[to] = playlistFavs[from];
  delete playlistFavs[from];
}

// A favourite changed anywhere (this page, another device, a Subsonic app, Home Assistant): the server tells every open
// page of the account (its live channel's `favourite`, app/events.rs), so every heart shows it at once (the owner,
// 2026-10-25).
on<{ source: string; kind: string; items: string[]; on: boolean }>('favourite', (c) => {
  for (const id of c.items) {
    if (c.kind === 'playlist') playlistFavs[id] = c.on;
    else if (c.kind === 'song' || c.kind === 'album') favs[k(c.source, id)] = c.on;
    // An artist's, by their id (LVA.2); the by-name list asked again where it was asked.
    else if (c.kind === 'artist') artistHearts[k(c.source, id)] = c.on;
    if (c.kind === 'album') {
      if (c.on) albumLists[c.source]?.add(id);
      else albumLists[c.source]?.delete(id);
    }
  }
  if (c.kind === 'artist' && c.source in artistLists) void loadArtistFavorites(c.source);
});

/** The hearts of artists by id read again, those the change log names (`artist:<source>/<id>`) or every one heard (all). */
function readArtistHearts(named: { source: string; id: string }[] | null) {
  const keys = named ? named.map((x) => k(x.source, x.id)).filter((key) => key in artistHearts) : Object.keys(artistHearts);
  for (const key of keys) {
    const slash = key.indexOf('/');
    const [source, id] = [key.slice(0, slash), key.slice(slash + 1)];
    artistFavorite(source, id).then(
      (r) => keepArtistHeart(source, id, r.favorite),
      () => {},
    );
  }
}

/** The long-press on a row's heart: a favourite or not (a heavy tick, as Finamp's). */
export async function flipFavorite(source: string, id: string) {
  navigator.vibrate?.(25);
  // A server's track in its mode (decision 0098): its star there.
  if (source.startsWith('server:')) {
    const { serverStar } = await import('./serverMode.svelte');
    return serverStar(source, 'track', id, !isFavorite(source, id)).catch((e) => toast.fail(e, "The favourite didn't change"));
  }
  try {
    const s = await setTrackFavorite(source, id, !isFavorite(source, id));
    if (s.favorite !== null) setFavorite(source, id, s.favorite);
  } catch (e) {
    toast.fail(e, "The favourite didn't change");
  }
}

// Hearts changed elsewhere while this page was away (decision 0087, lib/changes): those the log names asked for again;
// every list known where it says all.
on<{ area: string; ids?: string[] | null }>('changed', ({ area, ids }) => {
  if (area !== 'favourites') return;
  const named = ids ? ids.map(favouriteOf).filter((x) => x !== null) : null;
  const all = named === null;
  const some = (what: string) => all || named.some((x) => x.what === what);
  const tracks: Record<string, string[]> = {};
  if (all) {
    for (const key of Object.keys(favs)) {
      const slash = key.indexOf('/');
      const [source, id] = [key.slice(0, slash), key.slice(slash + 1)];
      if (!albumLists[source]?.has(id)) (tracks[source] ??= []).push(id);
    }
  } else for (const x of named) if (x.what === 'track') (tracks[x.source] ??= []).push(x.id);
  for (const [source, list] of Object.entries(tracks)) void loadFavorites(source, list);
  if (some('album')) for (const source of Object.keys(albumLists)) void loadAlbumFavorites(source);
  if (some('artist')) for (const source of Object.keys(artistLists)) void loadArtistFavorites(source);
  if (some('artist')) readArtistHearts(all ? null : named.flatMap((x) => (x.what === 'artist' ? [x] : [])));
  if (some('playlist') && playlistFavsAsked) {
    playlistFavsAsked = false;
    void loadPlaylistFavorites();
  }
});
