// An album not in the library opened (W9, C54): its record's page (`album:cratarr/al-<n>`), wherever it is found (an artist's
// missing albums, Beyond, the search's known elsewhere, Spotify, a label). A row no record holds yet is made one by the server
// from what its sources know it by (`POST /api/records/open`, Q33: kept at open), never by its names; a row known by no
// source opens its Bandcamp album, where it has one. Pure.

/** What a row knows of the album it is. */
export type Openable = {
  /** The record that holds it (`al-<n>`). */
  record?: string | null;
  release_group?: string | null;
  discogs_master?: number | null;
  discogs_release?: number | null;
  title: string;
  artist: string;
  year?: number | null;
  /** Its album page on Bandcamp. */
  bandcamp?: string | null;
};
/** What `POST /api/records/open` takes: what the sources know it by, its names, and the label whose page opened it. */
export type RecordOpenBody = {
  release_group?: string;
  discogs_master?: number;
  discogs_release?: number;
  title: string;
  artist: string;
  year?: number;
  label?: string;
  /** The artist (`ar-<n>`) whose "Not in your library" it was opened from: the record credited to them (SCENARIOS-CI CI.5). */
  of?: string;
  /** The Bandcamp page the row or card showed: its record holds it from its first answer (SRC-5). */
  bandcamp?: string;
};
export type HowToOpen = { record: string } | { open: RecordOpenBody } | { bandcamp: string } | null;

/** How a row opens: its record; else made one by its references (and tied to `label`, where a label's page opened it; credited to
 *  `of`, an artist's id, where their page's "Not in your library" did: CI.5); else its Bandcamp album; else not at all. Names alone
 *  never open a record. */
export function howToOpen(x: Openable, label?: string | null, of?: string | null): HowToOpen {
  if (x.record) return { record: x.record };
  const refs: Partial<RecordOpenBody> = {
    ...(x.release_group ? { release_group: x.release_group } : {}),
    ...(x.discogs_master ? { discogs_master: x.discogs_master } : {}),
    ...(x.discogs_release ? { discogs_release: x.discogs_release } : {}),
  };
  const by = of && /^ar-\d{1,15}$/.test(of) ? { of } : {};
  const page = x.bandcamp ? { bandcamp: x.bandcamp } : {};
  if (Object.keys(refs).length) return { open: { ...refs, title: x.title, artist: x.artist, ...(x.year ? { year: x.year } : {}), ...(label ? { label } : {}), ...by, ...page } };
  return x.bandcamp ? { bandcamp: x.bandcamp } : null;
}

/** What a Discover card knows of its album (0.19.4, the owner 2026-12-11, by question: "a card opens its record"). */
type Card = { album: string; artist: string; year: number | null; release_group: string | null; bandcamp?: string | null };

/** A Discover card as a row that opens, as search's (`openNotHad`): its record made from its release group first (W9), its
 *  Bandcamp album only where it has none; neither, its menu. */
export function cardOpenable(a: Card): Openable {
  return { release_group: a.release_group, title: a.album, artist: a.artist, year: a.year, bandcamp: a.bandcamp ?? null };
}
