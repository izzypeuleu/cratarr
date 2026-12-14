// A record not had, as GET /api/artists/missing and /api/discover/missing send it (discover::Missing, the record list's row
// shape since 3a-5: its record as `id`, its credit as `credit`, its kind as `type`). A list row no record holds has no `id`:
// it opens by its references (`openNotHad`, as a label's rows do). One place for the artist page and Discover (0.18.3).
import type { MissingAlbum } from './api';
import type { Openable } from './openRecord';

/** A record row as the lists send it (a missing album, a label's row): what it is known by. */
type Known = { id?: string | null; release_group?: string | null; discogs_master?: number | null; discogs_release?: number | null; bandcamp?: string | null; credit: string; title: string; year?: number | null };
/** A record row's key in a keyed list, never its place (0.18.4: rows keyed by place kept their covers under new titles): its record,
 *  else its release group, else its Discogs master or release, else its Bandcamp page, else its names. */
export const rowKey = (m: Known): string =>
  m.id ??
  m.release_group ??
  (m.discogs_master != null ? `d${m.discogs_master}` : m.discogs_release != null ? `r${m.discogs_release}` : (m.bandcamp ?? `${m.credit}/${m.title}/${m.year ?? ''}`));
/** A missing album's key (`rowKey`). */
export const missingKey = (m: MissingAlbum): string => (m.versions?.length ? `v:${m.versions.map(rowKey).join('+')}` : rowKey(m));

/** What opening it takes: its record where one holds it, else what the sources know it by. */
export const missingOpenable = (m: MissingAlbum): Openable => ({
  record: m.id ?? null,
  release_group: m.release_group ?? null,
  discogs_master: m.discogs_master ?? null,
  discogs_release: m.discogs_release ?? null,
  title: m.title,
  artist: m.credit,
  year: m.year,
  bandcamp: m.bandcamp ?? null,
});

/** Its line under the title: the credit, the year, and a kind other than Album. */
export const missingLine = (m: MissingAlbum): string => `${m.credit}${m.year ? ` · ${m.year}` : ''}${m.type && m.type !== 'Album' ? ` · ${m.type}` : ''}`;

/** A card of several versions (the discography fold): "2 versions"; none for a single record. */
export const versionsLine = (m: MissingAlbum): string | null => ((m.versions?.length ?? 0) > 1 ? `${m.versions!.length} versions` : null);
