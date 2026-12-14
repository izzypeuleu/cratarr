// What a read answers from the device: the index's rows in the shapes Cratarr gives the pages (`GET /api/albums`, a record's view), so
// that a page cannot tell one from the other. Pure. What Cratarr says and the index does not hold is left as a list with nothing to
// say would leave it: what the viewer may do with a copy (nothing, with Cratarr away), a record's own tags, plays, words, verdicts.
// The rows say which copy plays by their order (`copy_for` stays the server's); lib/copiesRule reads the rest.
import type { AlbumCopy, AlbumsSource, AlbumsView, AlbumView, ArtistView, LibraryInfo, ListedAlbum, PlaylistRow, SearchKind, SearchAnswer } from './api';

/** Rows as the rules crate writes them (server/rules/src/index/read.rs, find.rs), its types (rules::index::answers), which a
 *  rules test reads every answer back as with nothing over. */
import type { IndexLibrary as LibraryRow } from './generated/IndexLibrary';
import type { IndexCopy as CopyRow } from './generated/IndexCopy';
import type { IndexRecord as RecordRow } from './generated/IndexRecord';
import type { IndexTrack as TrackRow } from './generated/IndexTrack';
import type { IndexFoundArtist as FoundArtist } from './generated/IndexFoundArtist';
import type { IndexFoundRecord as FoundRecord } from './generated/IndexFoundRecord';
import type { IndexFoundTrack as FoundTrack } from './generated/IndexFoundTrack';
import type { ListRows } from './generated/ListRows';
import type { RecordRows } from './generated/RecordRows';
import type { ArtistRows } from './generated/ArtistRows';
import type { FoundRows } from './generated/FoundRows';
export type { LibraryRow, CopyRow, RecordRow, TrackRow, ListRows, RecordRows, ArtistRows, FoundRows };

/** Cratarr's own library, the one an index holds, as the pages name it. */
export const OWN = 'cratarr';
/** One's own music, as the lists name it for its owner: an index has one name for everyone (app::device_index). */
const YOUR_MUSIC = 'Your music';

function infoOf(l: LibraryRow, account: string | null): LibraryInfo {
  const mine = l.owner !== null && l.owner === account;
  return { id: l.key, name: mine ? YOUR_MUSIC : l.name, kind: l.kind, fetcher: null, owner: l.owner, mine, colour: l.colour, quality: 'none', seen: true, seen_why: null, naming: null };
}

const copyOf = (c: CopyRow, at: number): AlbumCopy => ({
  library: c.library,
  format: c.format,
  kbps: c.kbps,
  bits: c.bits,
  rate: c.rate,
  deletable: false,
  keepable: false,
  keep_to: null,
  lacks: [],
  plays: at === 0,
  added: c.added,
  size: c.size,
  tracks: c.tracks,
  job: null,
});

function listedOf(r: RecordRow): ListedAlbum {
  const plays = r.copies[0];
  return {
    id: r.id,
    title: r.title,
    artist: r.artist || null,
    year: r.year,
    added: r.added,
    // A copy's library is its folder's id (CU17), no folder: the device knows no path.
    path: null,
    tracks: r.tracks,
    format: plays?.format ?? null,
    bitrate_kbps: plays?.kbps ?? null,
    duration_secs: r.seconds,
    tags: [],
    copies: r.copies.map(copyOf),
    // As the server's list (3a-3): every row, one artist too; the index has their names alone.
    artists: r.artists.map((name) => ({ id: null, name })),
    type: r.kind,
    secondary: r.secondary,
    ...(r.whole_tracks === null ? {} : { whole_tracks: r.whole_tracks }),
  };
}

/** The Library's list, as of `at` (ms), for `account`. */
export function listView(rows: ListRows, account: string | null, at: number): AlbumsView {
  const libraries = [...rows.libraries].sort((a, b) => a.order - b.order);
  const source: AlbumsSource = {
    id: OWN,
    label: 'Cratarr',
    supported: true,
    albums: rows.records.map(listedOf),
    error: null,
    as_of: Math.floor(at / 1000),
    libraries: libraries.map((l) => l.key),
    library_info: libraries.map((l) => infoOf(l, account)),
  };
  return { sources: [source], trash_days: 0, music: libraries.find((l) => l.kind === 'main')?.name ?? null };
}

const rowOf = (album: string) => (t: TrackRow): PlaylistRow => ({
  entry: t.line,
  file: t.line.slice(t.line.lastIndexOf('/') + 1),
  id: t.id,
  name: t.title,
  artist: t.artist,
  album,
  duration_secs: t.seconds,
  missing: false,
});

/** A record's view, its rows in the order they play. */
export function recordView({ record, tracks }: RecordRows): AlbumView {
  const plays = record.copies[0];
  return {
    source: OWN,
    id: record.id,
    title: record.title,
    artist: record.artist || null,
    year: record.year,
    genres: record.genres,
    format: plays?.format ?? null,
    bitrate_kbps: plays?.kbps ?? null,
    rows: tracks.map(rowOf(record.title)),
    ...(record.added === null ? {} : { added: record.added }),
  };
}

/** An artist as their panel shows them, by their id or the name asked, named as the index names them. What is theirs alone (a
 *  favourite, a photo's id) is left out, as Cratarr's. */
export function artistPanel({ id, name: theirs, albums, appears_on, tracks }: ArtistRows, name: string): ArtistView {
  return {
    source: OWN,
    name: theirs ?? name,
    ...(id ? { id } : {}),
    albums: albums.map(listedOf),
    appears_on: appears_on.map(listedOf),
    rows: tracks.map((t) => ({ ...rowOf(t.album)(t), album_id: t.record })),
  };
}

/** What an index can be asked to find: the library's own kinds. Everything else search knows lies with Cratarr, and is left out (decision
 *  0101: search offline is the library's tier only), with no notice. */
export const FOUND_KINDS: readonly SearchKind[] = ['artist', 'album', 'track'];
/** How much of `top` each kind has a claim to, and how long it is, as Cratarr's (app::search). */
const WEIGHT = { artist: 1, album: 0.95, track: 0.8 };
const TOP = 8;

const line = (...parts: (string | number | null)[]) => parts.filter((p) => p !== null && p !== '').join(' · ');
const coverOf = (record: string) => `/api/albums/${OWN}/${record}/cover`;

const artistFound = (a: FoundArtist) => ({
  kind: 'artist' as const,
  subject: `artist:${OWN}/${a.name}`,
  title: a.name,
  // An artist with tracks and no album of their own: no count, as Cratarr's (app::search).
  sub: a.records === 0 ? '' : a.records === 1 ? '1 album' : `${a.records} albums`,
  cover: `/api/artists/${a.id}/photo`,
  id: a.id,
  score: a.score,
  matched: [{ on: 'name' as const, text: a.name }],
});

const recordFound = (r: FoundRecord) => ({
  kind: 'album' as const,
  subject: `album:${OWN}/${r.id}`,
  title: r.title,
  sub: line(r.artist, r.year),
  cover: coverOf(r.id),
  score: r.score,
  matched: [{ on: r.on, text: r.on === 'name' ? r.title : r.artist }],
});

const trackFound = (t: FoundTrack) => ({
  kind: 'track' as const,
  subject: `album:${OWN}/${t.record}`,
  title: t.title,
  sub: line(t.artist, t.album),
  cover: coverOf(t.record),
  track: t.id,
  artist: t.artist ?? undefined,
  album: t.album || undefined,
  album_id: t.record,
  duration_secs: t.seconds ?? undefined,
  score: t.score,
  matched: [{ on: t.on, text: t.on === 'name' ? t.title : (t.artist ?? '') }],
});

/** A search's answer from what the index found. `top`, as Cratarr's, on the first page alone. */
export function foundView(rows: FoundRows, q: string, offset: number): SearchAnswer {
  const groups: SearchAnswer['groups'] = {};
  if (rows.artists) groups.artist = { total: rows.artists.total, items: rows.artists.rows.map(artistFound) };
  if (rows.records) groups.album = { total: rows.records.total, items: rows.records.rows.map(recordFound) };
  if (rows.tracks) groups.track = { total: rows.tracks.total, items: rows.tracks.rows.map(trackFound) };
  const best = offset > 0 ? [] : (['artist', 'album', 'track'] as const).flatMap((kind) => (groups[kind]?.items ?? []).slice(0, TOP).map((i) => ({ ...i, score: (i.score ?? 0) * WEIGHT[kind] })));
  return { q, groups, top: best.sort((a, b) => b.score - a.score).slice(0, TOP) };
}

/** The number in a record's id; null for an id that is none of the index's. */
export const recordNumber = (id: string) => (/^al-\d+$/.test(id) ? Number(id.slice(3)) : null);
