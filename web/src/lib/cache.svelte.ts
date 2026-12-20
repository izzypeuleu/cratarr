// The one page cache's binding (DOMAIN-CORE §13; lib/entityCache holds its logic, on @tanstack/query-core): one cache per kind for
// the page, records asking the server's GET /api/records/{id}, artists GET /api/artists/ar-<n> (SCENARIOS-DC3 LVA.2) and labels
// GET /api/labels/la-<n>?from= (D1), kept
// current by the live channel's `changed` (and the change log's, which lib/changes tells the same way), each id to its own kind;
// and an entity as a component reads it, a rune that follows its id and place.
import { untrack } from 'svelte';
import { ApiError, getArtistEntity, getLabel, getRecord } from './api';
import { ArtistCache, ARTIST_PLACE, type ArtistEntity } from './artistCache';
import { LabelCache, type LabelEntity } from './labelCache';
import { KEEP_MS, look, onChanged, type Changed, type EntityCache, type Place, type Shown as ShownOf } from './entityCache';
import { on } from './events.svelte';
import { loadMe } from './me.svelte';
import { hiddenLibraries } from './listFilter.svelte';
import { artistJoined, labelJoined } from './panel.svelte';
import { RecordCache, type Shown } from './recordCache';
import { errorWords } from './said';

export type { Place, RecordEntity, Shown } from './recordCache';
export type { ArtistEntity } from './artistCache';
export type { LabelEntity } from './labelCache';

const goneOf = (e: unknown) => (e instanceof ApiError && e.status === 404 ? errorWords(e, "It isn't in the library any more.") : null);

/** The page's one record cache. */
export const records = new RecordCache(getRecord, goneOf);
/** The page's one artist cache (LVA.2): the header, a record's chip and a row of one artist read one entry. */
export const artists = new ArtistCache((id, place) => getArtistEntity(id, place), goneOf);
/** Where an artist is asked from now: the libraries' switch in it (0.18.12), so its counts and its relations' `had` leave the ones
 *  switched off out, under that place's own epoch. */
export const artistPlace = (): Place => ({ ...ARTIST_PLACE, without: hiddenLibraries() ?? [] });
/** Where the artist page (and a chip) asks: every library, the switch ignored there (0.19.7, the owner, 2026-12-18:
 *  "When viewing an artist the switch should not control that"); a list's rows of artists keep [`artistPlace`]. */
export const artistPagePlace = (): Place => ARTIST_PLACE;

/** The page's one label cache (D1): its page, its sheet and a search's row of it read one entry. */
export const labels = new LabelCache(getLabel, goneOf);

on<Changed>('changed', (c) => onChanged({ record: records, artist: artists, label: labels }, c, () => void loadMe()));
// A label joined into another (LVA.3's label row): the panel's history and address follow.
labels.onMove(labelJoined);
// An artist joined into another, told or answered so (LVA.3): the panel's history and address follow.
artists.onMove(artistJoined);

/** An entity as a sheet or a page shows it (LV5–LV7), read through its kind's cache and kept current while it shows: `shown`, and
 *  `look`, the one loading rule's verdict: from the moment nothing current shows, what was shown is kept 300 ms, then the
 *  loader. None asked while `get` gives none. */
function entityOf<E extends { id: string; rev: number; epoch: string }>(cache: EntityCache<E>, get: () => { id: string; place: Place } | null) {
  const s = $state<{ shown: ShownOf<E> | null; since: number; now: number }>({ shown: null, since: Date.now(), now: Date.now() });
  $effect(() => {
    const asked = get();
    if (!asked) return void (s.shown = null);
    const { id, place } = asked;
    let t: ReturnType<typeof setTimeout> | undefined;
    let waiting = false;
    const waitFrom = () => {
      s.since = s.now = Date.now();
      clearTimeout(t);
      t = setTimeout(() => (s.now = Date.now()), KEEP_MS);
    };
    waitFrom();
    const stop = cache.watch(id, place, (x) => {
      if (!x.current && !waiting) waitFrom();
      waiting = !x.current;
      s.shown = x;
    });
    return () => {
      clearTimeout(t);
      stop();
    };
  });
  return {
    get shown() {
      return s.shown;
    },
    get look() {
      return s.shown ? look(s.shown, s.now - s.since) : 'none';
    },
  };
}

/** A record as a sheet or a page shows it (LV5–LV7). `get` gives none where what shows is no record of Cratarr's own (another
 *  server's album, the device's): none asked. */
export const recordOf = (get: () => { id: string; place: Place } | null): { readonly shown: Shown | null; readonly look: ReturnType<typeof look> } => entityOf(records, get);

/** Artists as a list's rows show them (LVA.2's row: a search's artists): each of Cratarr's own by their id, read through the one
 *  artist cache and kept current while the list shows them, so a rename or a picture picked shows on the row as on their page. What
 *  each shows now (`of`); none for an artist the list doesn't show, or before their entry answers. */
export function artistsOf(get: () => readonly string[]): { of(id: string): ShownOf<ArtistEntity> | null } {
  const s = $state<{ by: Record<string, ShownOf<ArtistEntity>> }>({ by: {} });
  $effect(() => {
    const ids = [...new Set(get())];
    const place = artistPlace();
    // Written whole, never read here: an effect that reads what it writes runs again.
    s.by = {};
    let live = true;
    // Each watched outside this effect's reads: its first answer comes at once, and is written.
    const stops = ids.map((id) => untrack(() => artists.watch(id, place, (x) => void (live && (s.by[id] = x)))));
    return () => {
      live = false;
      for (const stop of stops) stop();
    };
  });
  return {
    of: (id) => s.by[id] ?? null,
  };
}

/** An artist as a page or a chip shows them (LVA.2): Cratarr's own by their id (`ar-<n>`), read through the one artist cache and
 *  kept current while shown; none for an artist known by name alone. */
export function artistOf(get: () => string | null): { readonly shown: ShownOf<ArtistEntity> | null; readonly look: ReturnType<typeof look> } {
  return entityOf(artists, () => {
    const id = get();
    return id ? { id, place: artistPagePlace() } : null;
  });
}

/** A label as its page or its sheet shows it (D1, LBL.1, LBL.2), from its place, read through the one label cache and kept current
 *  while shown (LVA.1); none asked while `get` gives none. */
export function labelEntityOf(get: () => { id: string; place: Place } | null): { readonly shown: ShownOf<LabelEntity> | null; readonly look: ReturnType<typeof look> } {
  return entityOf(labels, get);
}

/** Labels as a list's rows show them (search's label rows, D1): each by its id, read through the one label cache from the list's
 *  place and kept current while the list shows them. What each shows now (`of`); none before its entry answers. */
export function labelsOf(get: () => readonly string[], place: Place = { from: 'search' }): { of(id: string): ShownOf<LabelEntity> | null } {
  const s = $state<{ by: Record<string, ShownOf<LabelEntity>> }>({ by: {} });
  $effect(() => {
    const ids = [...new Set(get())];
    s.by = {};
    let live = true;
    const stops = ids.map((id) => untrack(() => labels.watch(id, place, (x) => void (live && (s.by[id] = x)))));
    return () => {
      live = false;
      for (const stop of stops) stop();
    };
  });
  return {
    of: (id) => s.by[id] ?? null,
  };
}

/** Records as a list's rows show them (MATCH.11/.12's offer: the other records credited the same way, by id), each read through the
 *  one record cache from the list's place and kept current while shown; none before its entry answers. */
export function recordsOf(get: () => readonly string[], place: Place = { from: 'library' }): { of(id: string): Shown | null } {
  const s = $state<{ by: Record<string, Shown> }>({ by: {} });
  $effect(() => {
    const ids = [...new Set(get())];
    s.by = {};
    let live = true;
    const stops = ids.map((id) => untrack(() => records.watch(id, place, (x) => void (live && (s.by[id] = x)))));
    return () => {
      live = false;
      for (const stop of stops) stop();
    };
  });
  return {
    of: (id) => s.by[id] ?? null,
  };
}
