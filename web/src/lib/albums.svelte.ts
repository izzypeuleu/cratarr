// What the album lists (Incoming, Collection) share: playing an album, and how its facts read.
import { whenChanged } from './dataChanged';
import { whenReadsMove } from './deviceIndex.svelte';
import { trackSteps } from './progress.svelte';
import { favouriteOf } from './changeLog';
import { notFetching, type Asked } from './requestState';
import { on } from './events.svelte';
import { leavePlayer } from './navStep.svelte';
import {
  albumView,
  getAlbumRating,
  getAlbums,
  getAlbumUses,
  setAlbumRating,
  type AlbumsView,
  type AlbumUse,
  type LibraryInfo,
  type ListedAlbum,
  albumsTracks,
  ApiError,
  openRecord,
  openArtist,
  openArtistById,
  notAnswered,
  type Task,
} from './api';
import type { DownloadedTrack } from './app.svelte';
import { player } from './live.svelte';
import type { LocalTrack } from './localPlayer.svelte';
import { playAlbumHere, playPlaylistFrom } from './output.svelte';
import { choosePlayer, port } from './player/port.svelte';
import { albumSubject, artistMoved, artistSubject, viewOver } from './panel.svelte';
import { tasks } from './tasks.svelte';
import { albumIdOf, BANDCAMP } from './bandcampPreview';
import { howToOpen, type Openable } from './openRecord';
import { wantFailed } from './wantPath';
import { artistSource, type ArtistOpen } from './artistIds';
import { prefs } from './prefs.svelte';
import { afterReplace, dotsOf, isLossless, quality, withCopyAdded, withCopyMoved, withoutCopy, type Dot, type Held } from './copiesRule';
import { shownIn } from './sources.svelte';
import { notStarted, startingPlay } from './didNotStart';
import { toast } from './toast.svelte';
import { can } from './capabilities.svelte';
import { Said } from './said';

/** The Library's list (GET /api/albums) as last read: the page shows it, and the album panel's menu finds the album's
 *  library there (what it may do with it). */
export const library = $state({ view: null as AlbumsView | null });
let reading: Promise<void> | null = null;
/** The list as last read, and its servers' lists as the page then held them (replaced whole when it changes one). */
let lastRead: { text: string; sources: AlbumsView['sources'] | null } = { text: '', sources: null };
/** Reads it (`fresh`: past the service worker's copy); one read at a time. */
// The Library's list read again whenever its records' files or places changed (lib/dataChanged: a fix's titles, years
// or lengths written; a record kept or moved), once it has been read.
whenChanged(['files', 'collection', 'words'], () => void (library.view && readLibrary(true).catch(() => {})));
// And when reads move: what it shows came from the other place.
whenReadsMove.add(() => void (library.view && readLibrary(true).catch(() => {})));

export function readLibrary(fresh: boolean): Promise<void> {
  reading ??= getAlbums(prefs.source || undefined, fresh)
    .then((v) => {
      // The same list read again (the kept copy, then the latest; every 30 s while the live channel is down) leaves the
      // page as it is: a whole Library replaced was all of it sorted and laid out again, the page held for half a
      // second each time (the owner, 2026-11-02: the Library took long before it responded). Not where the page has
      // changed it since (an album gone at once: lib/SeveralAlbums, the Library's own).
      const text = JSON.stringify(v);
      if (library.view && text === lastRead.text && library.view.sources === lastRead.sources) return;
      library.view = v;
      lastRead = { text, sources: library.view.sources };
    })
    .finally(() => (reading = null));
  return reading;
}

// The Library's albums by server: their ids, and the albums of each title. Made once per list read (the downloads
// look theirs up on every report of the app's).
type Index = Map<string, { ids: Set<string>; titled: Map<string, ListedAlbum[]>; held: Map<string, Held> }>;
const indexes = new WeakMap<AlbumsView, Index>();
function indexOf(view: AlbumsView): Index {
  let index = indexes.get(view);
  if (!index) {
    index = new Map();
    for (const s of view.sources) {
      const titled = new Map<string, ListedAlbum[]>();
      for (const a of s.albums) titled.set(a.title, [...(titled.get(a.title) ?? []), a]);
      index.set(s.id, { ids: new Set(s.albums.map((a) => a.id)), titled, held: new Map(s.albums.map((a) => [a.id, a])) });
    }
    indexes.set(view, index);
  }
  return index;
}

/** A record's libraries as dots in their colours, wherever one shows (decision 0034; 0.9.3, the owner: album cards, the
 *  album panel's header, search results), by lib/copiesRule. Its copies its own where it says, else the Library's
 *  list's (none until that is read). */
export function libraryDots(source: string, album: Held & { id: string }): Dot[] {
  const s = library.view?.sources.find((x) => x.id === source);
  if (!s) return [];
  const held = album.copies || album.library ? album : indexOf(library.view!).get(source)?.held.get(album.id);
  return held ? dotsOf(held, s.library_info, shownIn(source)) : [];
}

/** A record as the Library's list has it, and that server's list: what its copies are and allow. */
export function listedAlbum(source: string, id: string) {
  const s = library.view?.sources.find((x) => x.id === source);
  const a = s?.albums.find((x) => x.id === id);
  return s && a ? { s, a } : null;
}

/** Each listed record `changes` names, changed at once, before the list is read again: the Library's list and what its
 *  ids are found by are replaced whole, and it is not taken for the list as last read. */
function changeListed(changes: { source: string; id: string }[], change: (a: ListedAlbum, i: number) => ListedAlbum | null) {
  const v = library.view;
  if (!v) return;
  const at = new Map(changes.map((c, i) => [`${c.source}/${c.id}`, i]));
  const sources = v.sources.map((s) => ({
    ...s,
    albums: s.albums.flatMap((a) => {
      const i = at.get(`${s.id}/${a.id}`);
      return i === undefined ? a : (change(a, i) ?? []);
    }),
  }));
  library.view = { ...v, sources };
}

/** Copies gone (deleted, or taken in by a Replace). Answers the records that went with them: a record stays while one
 *  copy does, and it is what stays that the page goes on showing. */
export function copiesGone<G extends { source: string; id: string; from?: string }>(gone: G[]): G[] {
  changeListed(gone, (a, i) => withoutCopy(a, gone[i].from));
  return gone.filter((g) => !listedAlbum(g.source, g.id));
}

/** Copies that took a main library's copy's place (Replace): from Incoming each left it, from someone's own music each stays
 *  (RY02.4, `afterReplace`). */
export function copiesReplaced(replaced: { source: string; id: string; from?: string; kind?: LibraryInfo['kind'] }[]) {
  changeListed(replaced, (a, i) => afterReplace(a, replaced[i].from, replaced[i].kind));
}

/** Copies made (Copy to, T3): their records stay as they were, each with its new copy. */
export function copiesAdded(added: { source: string; id: string; from?: string; to: string }[]) {
  changeListed(added, (a, i) => withCopyAdded(a, added[i].from, added[i].to));
}

/** Copies moved: their records stay, each copy in its new library. */
export function copiesMoved(moved: { source: string; id: string; from?: string; to: string }[]) {
  changeListed(moved, (a, i) => withCopyMoved(a, moved[i].from, moved[i].to));
}

/** A track downloaded in the app: its album in the Library. A download's own album id where the Library lists it;
 *  else (a download from before a playlist's rows said their albums; a record's id does not move) the Library's album of
 *  that name on its server, the track's artist's when several have the name. Else its own id, or null. */
export function albumOfDownload(t: DownloadedTrack): string | null {
  const listed = library.view && indexOf(library.view).get(t.source);
  if (!listed || (t.album_id && listed.ids.has(t.album_id)) || !t.album) return t.album_id;
  const named = listed.titled.get(t.album) ?? [];
  const found = named.length > 1 ? named.filter((a) => a.artist === t.artist || (!!t.artist && !!a.artists?.some((x) => x.name === t.artist))) : named;
  return found.length === 1 ? found[0].id : t.album_id;
}

/** The album being started (its Play buttons wait meanwhile). */
export const albumPlay = $state({ starting: null as string | null });

/** Plays an album where the page plays (decision 0022); with no player to play on, it says so (0.12). `copy`: Play from,
 *  its copy in this library, for that queue alone. */
export async function playListedAlbum(source: string, a: Pick<ListedAlbum, 'id' | 'title'>, copy?: string) {
  if (albumPlay.starting) return;
  albumPlay.starting = a.id;
  try {
    startingPlay(a.title, a.id);
    if (!(await playAlbumHere(source, a.id, a.title, copy))) choosePlayer();
  } catch (e) {
    notStarted(e, a.title, a.id);
  } finally {
    albumPlay.starting = null;
  }
}

/** Several albums' tracks, one album after another, in each album's order (an album's select bar). */
export async function tracksOfAlbums(list: { source: string; a: ListedAlbum }[]): Promise<LocalTrack[]> {
  // One call for them all (0.9.4: thousands of album views at once timed out, "cannot reach", the owner 2026-10-25),
  // not asked where the server's list (0.11) says it has no such call.
  if (can('batches') !== false)
    try {
      const { tracks } = await albumsTracks(list.map(({ source, a }) => ({ source, id: a.id })));
      return tracks.map((t) => ({ source: t.source, id: t.id, name: t.name, artist: t.artist ?? null, album: t.album ?? null, album_id: t.album_id, duration_secs: t.duration_secs ?? null }));
    } catch (e) {
      // A server before it (no such call): album by album as below; anything else is the error it is.
      if (!(e instanceof ApiError && (e.status === 404 || e.status === 405))) throw e;
    }
  // A few albums at a time: thousands at once waited in the browser's line until they timed out.
  const views: { r: Awaited<ReturnType<typeof albumView>>; a: ListedAlbum }[] = new Array(list.length);
  let next = 0;
  // The bar at the top says how far it is (lib/progress).
  await trackSteps(list.length, (step) =>
    Promise.all(
      Array.from({ length: Math.min(6, list.length) }, async () => {
        while (next < list.length) {
          const i = next++;
          const { source, a } = list[i];
          views[i] = { r: await albumView(source, a.id), a };
          step();
        }
      }),
    ),
  );
  return views.flatMap(({ r, a }) =>
    r.rows
      .filter((x) => x.id && !x.missing)
      .map((x) => ({ source: r.source, id: x.id!, name: x.name ?? x.file, artist: x.artist, album: x.album, album_id: a.id, duration_secs: x.duration_secs })),
  );
}

/** Plays, puts next or queues several albums, one after another: here when the output is this browser (decision
 *  0022), else on the server's player (as the panel's ticked tracks). */
export async function playAlbums(list: { source: string; a: ListedAlbum }[], mode: 'play' | 'next' | 'last') {
  const tracks = await tracksOfAlbums(list);
  if (!tracks.length) throw new Said('Those albums have no tracks.');
  const source = tracks[0].source;
  if (mode === 'play') await playPlaylistFrom(list.length === 1 ? list[0].a.title : `${list.length} albums`, source, tracks, 0);
  else await port().enqueue(tracks, mode, source);
}

/** Whom a credit is under: "A feat. B" is A's (the albums are under the main artist). */
export const mainArtist = (artist: string | null | undefined) => artist?.split(/\s+(?:feat\.?|ft\.|featuring)\s+/i)[0].trim() || null;

/** Go to artist: the artist's panel (decided 2026-10-16, as Symfonium's), over what the panel views (back returns to
 *  it). From the full-screen player, which closes, or it would cover the panel. By their id where it is known, else by
 *  name, and the server says who that is (W10, lib/artistIds): something on Bandcamp or from Discover opens Cratarr's page. */
export function goToArtist(source: string, nameOrId: string) {
  // The player over the page closes once the artist shows (lib/navStep), or it would cover them.
  if (player.full) leavePlayer();
  viewOver(artistSubject(artistSource(source), nameOrId));
}

/** A Want that failed, said (lib/wantPath): out of reach it needs Cratarr, as a record not had does; else the server's words. */
export const sayWantFailed = (e: unknown) => toast.show({ text: wantFailed(e instanceof ApiError && !e.generic ? e.message : null, notAnswered(e)), tone: 'error' });
/** A Want made that nothing fetches (0.19.9 fix 15: the server's flag, its line the words), said; one Soulseek searches for, nothing. */
export function sayNotFetching(request: Asked) {
  const words = notFetching(request);
  if (words) toast.show({ text: words, tone: 'error' });
}

/** A related or Beyond artist opened (W10): their page by id; one Cratarr has no artist for yet opened by their MusicBrainz id
 *  first (`POST /api/artists/open`); refused that (Z8, 403: not one Beyond listed, for one who is no administrator), by name. */
export async function openArtistPage(x: ArtistOpen): Promise<void> {
  if ('id' in x) return goToArtist('cratarr', x.id);
  if ('mbid' in x) {
    try {
      const { artist, task } = await openArtist(x.mbid, x.name);
      goToArtist('cratarr', artist);
      if (task) void decided(artist, task);
      return;
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 403)) throw e;
    }
  }
  goToArtist('cratarr', x.name);
}

/** An artist here opened (SCENARIOS-DC3 REL.8; SCENARIOS-LOOKUPS LK.D3, LK.D4): `POST /api/artists/open { artist }`, which begins
 *  their reads as one job an artist where due (`artist:reads`) and answers at once. Where it names another artist (one joined into
 *  another) the page moves there; its job followed to its end, the artist is read again (what it read, also where nothing was told).
 *  In the background: a failed open shows nothing, the page shows what is stored. */
export async function openArtistHere(id: string, answered?: (artist: string) => void): Promise<void> {
  let answer: Awaited<ReturnType<typeof openArtistById>>;
  try {
    answer = await openArtistById(id);
  } catch {
    return;
  }
  // Counted as opened before the page moves to them: one open per opening (REL.8).
  if (answer.artist) answered?.(answer.artist);
  if (answer.artist && answer.artist !== id) artistMoved('cratarr', id, answer.artist);
  if (answer.task) void readsEnded(answer.artist || id, answer.task);
}
async function readsEnded(artist: string, task: Task) {
  try {
    await tasks.ended(task);
  } catch {
    /* gone: read again all the same */
  }
  const { artists } = await import('./cache.svelte');
  artists.after(artist);
}

/** An open's job followed to its end (SCENARIOS-LOOKUPS LK.P1): where it decided on another artist than the open answered,
 *  the page moves there, as to an id the server names; a job that fails leaves it on the artist answered. */
async function decided(answered: string, task: Task) {
  try {
    const ended = await tasks.ended(task);
    const to = (ended.result as { artist?: unknown } | null)?.artist;
    if (!ended.error && typeof to === 'string' && to !== answered) artistMoved('cratarr', answered, to);
  } catch {
    /* gone: the page stays on the artist answered */
  }
}

/** An album not in the library opened (W9, lib/openRecord): its record's page, made one first where no record holds it yet,
 *  over what the panel views; else its Bandcamp album. A row the server can't make a record of throws, for its opener to say. */
export async function openNotHad(x: Openable, label?: string | null, of?: string | null): Promise<void> {
  const how = howToOpen(x, label, of);
  if (!how) return;
  if ('record' in how) return viewOver(albumSubject('cratarr', how.record));
  if ('bandcamp' in how) return viewOver(albumSubject(BANDCAMP, albumIdOf(how.bandcamp)));
  const { record } = await openRecord(how.open);
  viewOver(albumSubject('cratarr', record));
}


// How the owner used the albums (decided 2026-10-16): plays, last played and rating, per server, for the Library's
// orders (Plays, Last played, Rating); the filter's switches are the server's (lib/listFilter). Read when one is chosen,
// and again each time (plays change).
export const albumUses = $state<Record<string, Record<string, AlbumUse>>>({});
const NOT_USED: AlbumUse = { plays: 0, rating: 0 };
export const useOf = (source: string, id: string): AlbumUse => albumUses[source]?.[id] ?? NOT_USED;
export async function loadAlbumUses(source: string) {
  // The device's own music (local mode, decision 0052) is none of Cratarr's: no plays to ask about.
  if (source === 'device') return;
  try {
    albumUses[source] = await getAlbumUses(source);
  } catch {
    /* the orders fall back to the albums' own order */
  }
}

// An album's rating, the one its menu and its About show (lib/RatingStars): `source/id` → 0–5, null where the server
// keeps none (no stars then).
export const albumRatings = $state<Record<string, number | null>>({});
export function loadAlbumRating(source: string, id: string) {
  getAlbumRating(source, id).then(
    (r) => (albumRatings[`${source}/${id}`] = r.rating),
    () => {},
  );
}
// Ratings changed elsewhere while this page was away (decision 0087, lib/changes): those shown here asked for again.
on<{ area: string; ids?: string[] | null }>('changed', ({ area, ids }) => {
  if (area !== 'ratings') return;
  const named = ids?.flatMap((i) => {
    const x = favouriteOf(i);
    return x && x.what === 'album' ? [`${x.source}/${x.id}`] : [];
  });
  for (const key of named ?? Object.keys(albumRatings)) {
    if (!(key in albumRatings)) continue;
    const slash = key.indexOf('/');
    loadAlbumRating(key.slice(0, slash), key.slice(slash + 1));
  }
});
/** A tap on a star: that rating, or none when it is the one it has; shown at once, back as it was when refused. */
export async function rateAlbum(source: string, id: string, stars: number) {
  const key = `${source}/${id}`;
  const was = albumRatings[key] ?? 0;
  const now = was === stars ? 0 : stars;
  const set = (r: number) => {
    albumRatings[key] = r;
    const uses = albumUses[source];
    if (uses) uses[id] = { ...(uses[id] ?? NOT_USED), rating: r };
  };
  set(now);
  navigator.vibrate?.(8);
  try {
    await setAlbumRating(source, id, now);
  } catch (e) {
    set(was);
    toast.fail(e, "The rating didn't change");
  }
}

/** An artist's picture on this device: kept as an album's cover is (lib/localCovers), under an id no album has. */
export const artistPictureId = (name: string) => `artist:${name}`;

type Quality = Pick<ListedAlbum, 'format' | 'bitrate_kbps'>;
/** Whether a record loses nothing (lib/copiesRule's `isLossless`, the server's rule). */
export const lossless = (a: Quality) => isLossless(a.format, a.bitrate_kbps);
/** A record's quality, the one wording (lib/copiesRule). */
export { quality };
/** Lossy below 320 kbps somewhere. */
export const weak = (a: ListedAlbum) => !lossless(a) && a.bitrate_kbps !== null && a.bitrate_kbps < 320;
/** When an album was added: "14 Oct" (with the year when it is not this one), or as View's Dates say, how long ago
 *  ("today", "3 days ago", "2 months ago"), in the browser's language. */
export function addedOn(t: number) {
  if (prefs.relativeDates) return ago(t);
  const d = new Date(t * 1000);
  const year = d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric';
  return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year });
}

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });
/** How long ago `t` (epoch seconds) was, in the largest unit that fits: days in the first week, then weeks, months,
 *  years. Days are calendar days here (late yesterday is "yesterday", even an hour ago). */
function ago(t: number) {
  const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((midnight(new Date()) - midnight(new Date(t * 1000))) / 86_400_000);
  if (days < 7) return relative.format(-days, 'day');
  if (days < 30) return relative.format(-Math.floor(days / 7), 'week');
  if (days < 365) return relative.format(-Math.floor(days / 30.44), 'month');
  return relative.format(-Math.floor(days / 365.25), 'year');
}
