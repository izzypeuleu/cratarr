// A record's page and an artist's or a label's sections, as lists: where a list stands while the server reads it, why it has none,
// its count and a row's line, and the list words for a count the server gives (DL2: moved unchanged from lib/recordNotHad and
// lib/editions when what a record not had shows and its editions' lines became the server's). Pure.
import type { ListRead, NoList, RecordWords } from './api';
import { when } from './settings/when';
import { wordRows } from './wordRows';
import { wordKey } from './search';

/** The sources lists are read from, by name: a record's (MusicBrainz, Discogs, Bandcamp), an artist's (ListenBrainz, Last.fm)
 *  too; another by its id as the server says it. */
const SOURCES: Record<string, string> = { musicbrainz: 'MusicBrainz', discogs: 'Discogs', bandcamp: 'Bandcamp', listenbrainz: 'ListenBrainz', lastfm: 'Last.fm' };
export const sourceName = (id: string) => SOURCES[id] ?? id;
/** Whether About asks what Discogs keeps of an album (0.18.4): any record of Cratarr's, had or not (its open reads Discogs as its
 *  job); none for a Bandcamp album's page or another server's album, of which Cratarr keeps nothing. */
export const asksDiscogs = (source: string): boolean => source === 'cratarr';
/** Whether viewing an album's page opens its record (0.18.4; RV12, RN2.2): a record of Cratarr's by its id, had or not, so the
 *  server begins what is due of it (its facts, its group's, Discogs' by its link) as jobs. */
export const opensOnView = (source: string, id: string): boolean => source === 'cratarr' && /^al-\d+$/.test(id);
/** A record's About's Genres and Styles: what its header does not show (0.18.5, the owner 2026-12-02: "Only what's not
 *  above"). A record with words (decision 0097's one store) has them in its header: none here; another server's album or a
 *  Bandcamp page, the list's genres. Discogs' styles follow, each once, none shown already, compared by the key. */
export function aboutWords(words: RecordWords | null | undefined, listGenres: readonly string[], discogsStyles: readonly string[]): { genres: string[]; styles: string[] } {
  const rows = wordRows(words);
  // A record with words shows them in its header (lib/WordRows): About none of them again (0.18.5).
  const own = rows.some((r) => r.kind === 'genre' || r.kind === 'style');
  const genres = own ? [] : [...listGenres];
  const styles: string[] = [];
  const seen = new Set([...genres, ...rows.flatMap((r) => r.words)].map(wordKey));
  for (const s of discogsStyles) {
    const k = wordKey(s);
    if (!k || seen.has(k)) continue;
    seen.add(k);
    styles.push(s);
  }
  return { genres, styles };
}
/** "A", "A and B", "A, B and C". */
const names = (xs: string[]) => (xs.length < 2 ? xs.join('') : `${xs.slice(0, -1).join(', ')} and ${xs[xs.length - 1]}`);

/** Why a list is not there (F1's words, one way for a record's tracklist and a section's list): its sources switched off,
 *  held back until when, unanswered, then with none, each part's sources in the order given. */
function why(list: readonly { source: string; said: string; until?: number }[], said: (t: number) => string): string {
  const saying = (s: string) => list.filter((x) => x.said === s);
  const part = (s: string, one: string, more: string) => {
    const xs = saying(s).map((x) => sourceName(x.source));
    return xs.length ? [`${names(xs)} ${xs.length > 1 ? more : one}`] : [];
  };
  return [
    ...part('off', 'is switched off', 'are switched off'),
    ...saying('held').map((x) => `${sourceName(x.source)} is held back${x.until ? ` until ${said(x.until)}` : ''}`),
    ...part('unanswered', "didn't answer", "didn't answer"),
    ...part('none', 'has none', 'have none'),
    // A list no read has read yet (ENT.14, LK.D4: the artist's open's job reads it; F1's "not read yet").
    ...part('unread', "isn't read yet", "aren't read yet"),
  ].join('; ');
}


/** An empty album's line (F1): a record not had says why it has no tracks once the server's read of its list has ended, from
 *  its view's `no_list`, each part's sources in the order they were read (no source gave a list: a failed one is why). Anything
 *  else with no rows: "No tracks yet." as ever. */
export function emptyLine(v: { not_had?: boolean; looking?: boolean; no_list?: NoList[] }, said: (t: number) => string = when): string {
  if (!v.not_had) return 'No tracks yet.';
  const list = v.no_list ?? [];
  if (!list.length) return 'No tracklist: it has no reference to read one from';
  return `No tracklist: ${why(list, said)}`;
}

/** What a one-list view's track list shows where it has no rows (F6): for a record not had whose list the server reads, the
 *  standard loader saying the source it reads now, never a line; else the empty line (F1). */
export type EmptyPlace = { reading: string } | { line: string };
export function emptyPlace(v: { not_had?: boolean; looking?: boolean; reading?: string; no_list?: NoList[] }, said: (t: number) => string = when): EmptyPlace {
  if (v.not_had && v.looking) return { reading: v.reading ? `Reading its tracklist from ${sourceName(v.reading)}` : 'Reading its tracklist' };
  return { line: emptyLine(v, said) };
}

/** The rows a record not had shows from an answer (F6): once it showed rows, an answer with none while the server reads again
 *  keeps them, so the loader never comes back for it. */
export const keptRows = <T>(answer: T[], shown: T[] | null | undefined, v: { not_had?: boolean; looking?: boolean }): T[] =>
  v.not_had && v.looking && !answer.length && shown?.length ? shown : answer;

/** What a section filled by a background read shows (an artist's Not in your library and recommendations, F8; a label's Not
 *  in your library, F10), from its answer and how many rows it has to show: its rows; while it is read, the section's loader
 *  naming the source it reads now; once read, why it has none in F1's words; nothing where the read ended with none and no source
 *  failed, or once a source answered with rows (`answered`; the owner, 2026-12-20, by question: "if there is a source for a
 *  label, then another source not answering is no reason to be suspicious about unknown content": a failed one is asked again
 *  quietly). A source with none quiets nothing. Never absent while it is read. */
export type SectionPlace = 'rows' | { reading: string } | { line: string } | null;
export function sectionPlace(v: ListRead & { answered?: boolean }, rows: number, said: (t: number) => string = when): SectionPlace {
  if (rows) return 'rows';
  if (v.looking) return { reading: v.reading ? `Reading ${sourceName(v.reading)}…` : 'Reading…' };
  return v.no_list?.length && !v.answered ? { line: `No list: ${why(v.no_list, said)}` } : null;
}

/** The mark of the source a record's tracklist is read from (SB18): About's chip and the References sheet say it alike. */
export const TRACKLIST = 'Tracklist';


/** "1 track", "11 tracks". */
const tracksText = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'track' : 'tracks'}`;

/** A list head's count of tracks (F17): a record not had counts the rows it shows (its page's words narrowing them too), none where
 *  it shows none, never "0 tracks" beside a list or a loader; anything else its playable rows, as before. */
export const listCount = (v: { notHad: boolean; shown: number; playable: number }): string => (v.notHad ? (v.shown ? tracksText(v.shown) : '') : tracksText(v.playable));

/** How long a record not had waits to be asked again while the server reads its list (n: asks made for this opening), and
 *  an artist's or a label's section read in the background (F8, F10): soon at first, then seldom, with no last ask (the read
 *  is cut at the server's own limit, F1.9). */
export const lookAgainAfter = (n: number): number => (n < 8 ? 4000 : 30000);

type Ids = readonly { id: string }[] | null | undefined;

/** A row's second line on an album's page: its own artists where they are others than the record's credited ones; a file
 *  gone, said so, but never on a record not had, whose rows have no files to lose. Compared by artist (the owner, 2026-12-20:
 *  "Compare by artist"): the same artists by id, in any order or spelling, show nothing ("Sarathy Korwar & Upaj Collective"
 *  under a record credited "Sarathy Korwar And Upaj Collective"); a row or a record without ids, its text against the record's. */
export function albumRowSub(
  r: { missing?: boolean; artist?: string | null; artists?: Ids },
  notHad: boolean,
  record: { artist?: string | null; artists?: Ids } | null | undefined,
): string | undefined {
  if (r.missing && !notHad) return 'Missing file';
  if (!r.artist) return undefined;
  const [mine, its] = [r.artists?.map((a) => a.id) ?? [], record?.artists?.map((a) => a.id) ?? []];
  const same = mine.length && its.length ? new Set(mine).size === new Set(its).size && mine.every((id) => its.includes(id)) : r.artist === record?.artist;
  return same ? undefined : r.artist;
}

/** A card's mark where it stands for several editions: "2 editions"; none for one. */
export const editionsMark = (n: number | null | undefined): string | null => (n && n >= 2 ? `${n} editions` : null);
/** A row's line with the mark after its parts, as they are joined ("Applescal · 2012 · 2 editions"). */
export const withEditions = (line: string | null | undefined, n: number | null | undefined): string => [line, editionsMark(n)].filter(Boolean).join(' · ');

/** A record not had (C54), by its view's word (`not_had`, said with its rows, 0.19.9) or its head entity's state, whichever
 *  comes first: its rows never read as files gone while its head is on its way. */
export const isNotHad = (view: { not_had?: boolean } | null | undefined, head: { state: { is: string } } | null | undefined): boolean =>
  !!view?.not_had || head?.state.is === 'not_had';
