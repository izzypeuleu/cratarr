// A record's artist by hand (SCENARIOS-DC3 MATCH.11, MATCH.12): an administrator's split of a joint credit into its artists, or a
// change of the record's artist to another, on the one path with one Undo (`POST /api/artists/{id}/split | /change`, the generated
// `ByHand`); the other records credited the same way offered (`CreditOffer`), each ticked; Reset gives a record back its sources'
// credit. What the sheet decides of its own: the parts it proposes, each part's resolution before Confirm, the bodies. Pure.
import type { ArtistPicks } from './generated/ArtistPicks';
import type { ByHand } from './generated/ByHand';
import type { CreditPart } from './generated/CreditPart';

/** The parts a split proposes (MATCH.11): at "&" only, each trimmed; at no other word ("x", ","), the credit whole, to edit. */
export const proposedParts = (credit: string): string[] =>
  credit
    .split(' & ')
    .map((p) => p.trim())
    .filter(Boolean);

/** How a part resolves (MATCH.11, T-CRED-4, X8): the one artist here of its name (the picker's suggestions, by the name folded),
 *  the namesakes to pick from by hand, never the first; none of that name, a new artist made at the split. */
export type PartResolution = { artist: string } | { choose: string[] } | { new: true };
const fold = (s: string) => s.trim().toLowerCase().replace(/\s+/g, ' ');
export function partResolution(name: string, picks: readonly ArtistPicks['artists'][number][]): PartResolution {
  const same = picks.filter((p) => fold(p.name) === fold(name)).map((p) => p.id);
  if (same.length === 1) return { artist: same[0] };
  if (same.length > 1) return { choose: same };
  return { new: true };
}

/** A part as the sheet holds it: its name as given, the artist picked or resolved for it, or a new artist (`new`). */
export type Part = { name: string; artist: string | null; new?: boolean };
/** Confirm is on once there are two parts or more, each named and resolved (an artist, or a new one). */
export const confirmable = (parts: readonly Part[]): boolean => parts.length >= 2 && parts.every((p) => !!p.name.trim() && (!!p.artist || !!p.new));

/** A split's body: the record, each part (its name, the artist picked for it, none: a new one by its name), the records ticked. */
export const splitBody = (record: string, parts: readonly Part[], also: readonly string[]): ByHand => ({
  record,
  parts: parts.map((p): CreditPart => ({ name: p.name.trim(), ...(p.artist ? { artist: p.artist } : {}) })),
  also: [...also],
});
/** A change's body: the record, the artist picked (`into`) or a new one's name, the records ticked. */
export const changeBody = (record: string, to: { artist: string } | { name: string }, also: readonly string[]): ByHand => ({
  record,
  ...('artist' in to ? { into: to.artist } : { name: to.name.trim() }),
  also: [...also],
});

/** The picker's rows (MATCH.12), in the server's order (alike names first, then the search's), never the artist being changed. */
export const pickerRows = (picks: ArtistPicks, from: string): { id: string; name: string; alike: boolean }[] =>
  picks.artists.filter((p) => p.id !== from).map((p) => ({ id: p.id, name: p.name, alike: p.why === 'alike' }));

/** What the command says beside its Undo. */
export const handWords = (how: 'split' | 'change' | 'reset') => (how === 'split' ? 'Split into artists.' : how === 'change' ? 'Artist changed.' : 'Reset.');
