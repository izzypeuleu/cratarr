// How Bandcamp albums' lookups found an artist (SCENARIOS-BCA BCA.5, BCA.8; the owner, 2026-12-11, by question): said only in the
// artist's About sources, one line per album, and where the credit's name is shared, Choose again among its candidates (as
// MusicBrainz Picard's, Lidarr's and Plex's "Fix match").
import type { BandcampFoundBy } from './generated/BandcampFoundBy';

/** The About line for one album's lookup. */
const HOW: Record<BandcampFoundBy['how'], string> = {
  bandcamp_link: 'their page linked',
  album_link: 'the album linked',
  name: 'only one of that name',
  picked: 'picked',
};
export function foundLine(f: BandcampFoundBy): string {
  return `From Bandcamp as “${f.credit}” · ${HOW[f.how]}`;
}

/** Whether its line offers Choose again: a shared name's, with more than one candidate. */
export function choosesAgain(f: BandcampFoundBy): boolean {
  return f.candidates.length > 1;
}
