// More from, under a record (MORE; the owner, on production 0.17.0: a record of several artist chips showed More by for the first
// alone): a row per artist chip, in the chips' order, each the artist's other records here, newest first; a record shown under an
// earlier chip is not shown again, and an artist with nothing else here has no row (lib/AlbumMore draws each). Pure, so the tests
// take it as it is.
import { isArtistId, type AlbumChip, type ArtistOf } from './artistIds';
import { artistCredits } from './artistCredits';

/** A record as the library lists it, as far as More from reads it: its artists each with an id (3a-3; none on the device). */
type Listed = { id: string; title: string; artist: string | null; year: number | null; artists?: readonly ArtistOf[] | null };

/** Whether `a` is `who`'s: by id where the chip asks by an artist's id and the row names one (two of one name stay apart), else by
 *  name, one of its artists' or of its artist line's credits. */
const isBy = (a: Listed, who: AlbumChip) => {
  const name = who.label.toLowerCase();
  const id = who.ask && isArtistId(who.ask) ? who.ask : null;
  return !!a.artists?.some((x) => (id && x.id ? x.id === id : x.name.toLowerCase() === name)) || (!id && artistCredits(a.artist).includes(name));
};

/** `who`'s other records among `albums`, newest first: never `album` itself, nor one of an artist `above` (a row before it). */
export function moreFrom<A extends Listed>(albums: readonly A[], album: string, who: AlbumChip, above: readonly AlbumChip[] = []): A[] {
  return albums
    .filter((a) => a.id !== album && isBy(a, who) && !above.some((b) => isBy(a, b)))
    .sort((a, b) => (b.year ?? 0) - (a.year ?? 0) || a.title.localeCompare(b.title));
}

/** Whose rows come under a record: each chip's artist, in the chips' order, once (a chip of the same name and no other id is the
 *  same artist); a record of one chip (whose label is its whole credit line), its main artist `main`, asked as the chip asks. */
export function moreArtists(chips: readonly AlbumChip[], main: string | null): AlbumChip[] {
  if (chips.length < 2) return main ? [{ ask: chips[0]?.ask ?? null, label: main }] : [];
  const kept: AlbumChip[] = [];
  for (const c of chips) {
    const same = kept.some((k) => k.label.toLowerCase() === c.label.toLowerCase() && (!k.ask || !c.ask || k.ask === c.ask));
    if (!same) kept.push(c);
  }
  return kept;
}
