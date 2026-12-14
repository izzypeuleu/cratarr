// Every source the server asks, as Settings › Connections shows it (EQ1, EQ2; the owner, 2026-12-04: "All sources should be treated
// equally"): `GET /api/settings/sources` answers each one's label, whether it is on (null: no switch, Spotify's, a person's own
// connection alone) and its pace now. Each is a row in Discovery and metadata opening its own page. Pure, so the tests take it.

/** One source as the route answers it: the server's (SCENARIOS-S3 T2). */
import type { SourceSetting } from './generated/SourceSetting';
export type { SourceSetting };

/** The sources with a page of their own (a key, a background pass): the rest share one. */
export const PAGED: ReadonlySet<string> = new Set(['musicbrainz', 'discogs', 'acoustid', 'bandcamp', 'lastfm']);

/** The sources the shared page shows, in the server's order. */
export const plainSources = (all: SourceSetting[] | null): SourceSetting[] => (all ?? []).filter((s) => !PAGED.has(s.name));

const secs = (ms: number) => String(Number((ms / 1000).toFixed(2)));

/** Its pace in words: how far apart its questions go, and how many at once where more than one. */
export function paceLine(s: SourceSetting | null): string | null {
  if (!s || s.apart_ms === null || s.at_once === null) return null;
  const many = s.at_once > 1 ? `${s.at_once} at a time` : null;
  if (s.apart_ms > 0) return [`One question every ${secs(s.apart_ms)} s`, many].filter(Boolean).join(' · ');
  return many ?? 'One at a time';
}
