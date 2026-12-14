import type { FactView } from './generated/FactView';
import type { RelatedArtist } from './generated/RelatedArtist';
import { artistOpen, type ArtistOpen } from './artistIds';

/** One chip of the artist's About facts: its name, whether it ended (struck through), whether it is bright (records in the library)
 *  and how it opens; none for a fact that opens nothing (Real name). */
export type RelationChip = { name: string; past: boolean; bright: boolean; open: ArtistOpen | null };
export type RelationRow = { label: string; chips: RelationChip[] };

/** The relations' rows, each its kind's, in this order. */
const ROWS: [kind: string, label: string][] = [
  ['member', 'Members'],
  ['member_of', 'In'],
  ['performance_name', 'Also as'],
];

/** A name as compared with another: its case, its spaces. */
const plain = (v: string) => v.trim().replace(/\s+/g, ' ').toLowerCase();

/** Discogs' real name as About shows it, pure (0.19.1, the owner, 2026-12-08: Klein Volk's real name was its three members). Its
 *  names (split on "&", "and" and commas) all among the artist's `members`: not shown, Members says it. A `group` (MusicBrainz'
 *  type Group) or an artist with members otherwise: Full name (an abbreviation spelled out). One person: Real name. None when it
 *  is the artist's own name or there is none. */
export function realNameRow(realName: string | null, name: string, members: readonly string[], group = false): RelationRow | null {
  if (!realName?.trim() || plain(realName) === plain(name)) return null;
  const parts = realName
    .split(/\s*(?:,|&|\band\b)\s*/i)
    .map(plain)
    .filter(Boolean);
  const known = new Set(members.map(plain));
  if (known.size && parts.length && parts.every((p) => known.has(p))) return null;
  const label = group || members.length ? 'Full name' : 'Real name';
  return { label, chips: [{ name: realName, past: false, bright: true, open: null }] };
}

/** The About facts' rows (the owner, 2026-12-07): Real name (or Full name, lib's realNameRow), Discogs' fact; Members, In and Also
 *  as from the artist's relations as the server gives them, in its order. One rule for every chip: an artist here opens by its id,
 *  one not here with a MusicBrainz id through the related artists' open (lib/albums openArtistPage), one only Discogs names by
 *  name. `group`: MusicBrainz types the artist a Group. */
export function relationRows(relations: readonly FactView<RelatedArtist>[], realName: string | null, name: string, group = false): RelationRow[] {
  const out: RelationRow[] = [];
  const members = relations.filter((r) => r.value.kind === 'member').map((r) => r.value.name);
  const real = realNameRow(realName, name, members, group);
  if (real) out.push(real);
  for (const [kind, label] of ROWS) {
    const chips = relations
      .filter((r) => r.value.kind === kind)
      .map(({ value: r }) => ({
        name: r.name,
        past: r.past,
        bright: r.had,
        open: artistOpen({ id: r.artist, mbid: !r.artist && r.source === 'musicbrainz' ? r.id : null, name: r.name }),
      }));
    if (chips.length) out.push({ label, chips });
  }
  return out;
}
