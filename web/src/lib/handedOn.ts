// What a Discover card hands on to the Bandcamp album view it opens (BCA.9, the owner 2026-12-11, by question): its artists by id,
// from its own `credited` (never its line), so the view's chips open them at once and its open asks no lookup for them. Kept by the
// view's subject while the page runs.
import type { CardArtist } from './artistIds';

/** `artists` handed on to the view of `subject`; none: nothing kept. */
const handed = new Map<string, readonly CardArtist[]>();
export function handOn(subject: string, artists: readonly CardArtist[]): void {
  if (artists.length) handed.set(subject, artists);
  else handed.delete(subject);
}

/** What was handed on to the view of `subject`, if anything. */
export function handedOn(subject: string): readonly CardArtist[] | null {
  return handed.get(subject) ?? null;
}

/** The artists the view's open sends (`POST /api/albums/{source}/{album}/open`): those handed on by an id, as the server checks them. */
export function givenOf(artists: readonly CardArtist[] | null): ({ id: string } | { mbid: string })[] {
  return (artists ?? []).flatMap<{ id: string } | { mbid: string }>(({ open }) => ('id' in open ? [{ id: open.id }] : 'mbid' in open ? [{ mbid: open.mbid }] : []));
}
