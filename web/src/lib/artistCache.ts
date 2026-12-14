// The one page cache's artist kind (SCENARIOS-DC3 LVA.2, LVA.3; ENT.1, ENT.4; DOMAIN-CORE §13): every artist the page shows by
// its id is one entry under ['artist', id, epoch], its one answer as GET /api/artists/ar-<n> gives it. lib/entityCache holds the
// cache's logic; here what an artist's answer says beside itself, and what a page heads with it. Pure.
import type { ArtistEntity } from './generated/ArtistEntity';
import { entityKey, EntityCache, type Ask, type Changed, type KindRules, type Place, type Shown } from './entityCache';

export type { ArtistEntity };

/** Where an artist is asked from; the page asks with the libraries' switch in it (lib/cache.svelte's artistPlace, 0.18.12). */
export const ARTIST_PLACE: Place = { from: 'artist' };

/** An artist's key in the cache: its id and the epoch it was read under. */
export const artistKey = (id: string, epoch: string) => entityKey('artist', id, epoch);

/** An artist's answer (ENT.4): one joined into another names it (`{ is: "merged", into }`), and what shows it re-keys to that one
 *  (LVA.3), never showing it as current; one forgotten is its tombstone, its words shown where it is open. */
export const artistRules: KindRules<ArtistEntity> = {
  wentOf: (_asked, e) => (e.state.is === 'merged' && e.state.into ? e.state.into : null),
  tombstoneOf: (e) => (e.state.is === 'forgotten' ? e.state.words : null),
};

/** Whether a change heard (the live channel's, or the change log's told the same way) names the artist `id` (LVA.4): their id
 *  changed or forgotten, or every artist at once (a burst's `stale`, the log's `reset`). A join names the one they went into. */
export const namesArtist = (c: Changed, id: string): boolean =>
  !!id && (c.stale === 'artist' || c.reset === 'artist' || !!c.ids?.some((x) => x.id === id && x.op !== 'merged'));

/** The page's artists: `goneOf` the server's words where an answer says no artist has the id (a 404), else null. */
export class ArtistCache extends EntityCache<ArtistEntity> {
  constructor(ask: Ask<ArtistEntity>, goneOf: (e: unknown) => string | null) {
    super('artist', ask, goneOf, artistRules);
  }
}

/** A row of an artist a list found (a search's: LVA.2's row), as it shows: whom it opens (their id, the one a join took them into,
 *  LVA.3), their plain name, their number among the artists of it (shown where the list shows two, lib/artistIds artistLabel) and
 *  their picture. From their one entry where it is known, so a rename or a picture picked shows on the row as on their page; else
 *  as the list's answer said (nothing known yet, their read failed, forgotten: their page says the tombstone's words). After a join,
 *  the merged one's number and picture are not theirs: none until the entry they went into comes. */
export type ArtistRow = { id: string | null; name: string; number: number | null; cover: string | null };
export function artistRow(hit: { title: string; id?: string | null; number?: number | null; cover?: string | null }, s: Shown<ArtistEntity> | null | undefined): ArtistRow {
  const id = s?.id ?? hit.id ?? null;
  const p = s?.entity?.properties;
  if (p) return { id, name: p.name.value, number: p.number ?? null, cover: p.picture.stand_in ? null : (p.picture.url ?? null) };
  const same = id === (hit.id ?? null);
  return { id, name: hit.title, number: same ? (hit.number ?? null) : null, cover: same ? (hit.cover ?? null) : null };
}

/** What a page heads an artist with, from the entry it shows (ENT.1): its title as the server heads it ("Salamanda (2)" where a
 *  namesake is here), its plain name (what plays and is asked by name), its picture's address (none for the stand-in), and the
 *  tombstone's words where it is gone (ENT.4). None of it while nothing is known. */
export function artistHead(s: Shown<ArtistEntity> | null | undefined): { title: string | null; name: string | null; picture: string | null; gone: string | null } {
  const p = s?.entity?.properties;
  return {
    title: p?.title || null,
    name: p?.name.value || null,
    picture: p && !p.picture.stand_in ? (p.picture.url ?? null) : null,
    gone: s?.gone ?? null,
  };
}
