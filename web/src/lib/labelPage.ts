// A label's page (W11, C56; SCENARIOS-DC3 LBL.1, D1): its one entity as `GET /api/labels/la-<n>?from=` answers it (the generated
// `LabelEntity`): what the house has apart from what it hasn't (F10), each the one record list (LISTS: place `label`, kind `record`,
// its rows in the record row's shape), with their catalogue numbers and requests; its sources' lists read by the label's open's job
// (`POST /api/labels/open { label }`), a hundred at a time (OQ10 (a): "More" reads on as the list's end comes into view, `{ label,
// more }`). In the panel as `label:la-<n>`; a record's About names its labels as chips that open it, by its row or found or made by
// its reference first (F9). A row opens its record, made one at open from what its source knows it by and tied to the label
// (lib/openRecord). Pure.
import type { ListRead } from './api';
import type { LabelEntity } from './generated/LabelEntity';
import type { LabelEntry } from './generated/LabelEntry';
import type { LabelListRead } from './generated/LabelListRead';
import { editionsMark } from './recordPage';
import type { Openable } from './openRecord';

/** A label in the panel's address. */
export const LABEL = 'label:';
export const labelSubject = (id: string) => `${LABEL}${id}`;
/** The label a subject names (its id for life, `la-<n>`), else null. */
export function labelOf(viewed: string | null): string | null {
  const id = viewed?.startsWith(LABEL) ? viewed.slice(LABEL.length) : null;
  return id && /^la-\d{1,15}$/.test(id) ? id : null;
}

/** A kept address (UPG.10): 0.17's label crate `crate:label:<word>`, once its word is the label's id (the server resolves a kept item's
 *  word by the one label of its bare key), opens the label's page `label:la-<n>`; a word stays as it is, matched by name as before. */
export function labelAddress(subject: string): string {
  const id = subject.startsWith(`crate:${LABEL}`) ? subject.slice(`crate:${LABEL}`.length) : null;
  return id && labelOf(`${LABEL}${id}`) ? `${LABEL}${id}` : subject;
}

/** A label's reference where it has no row yet (F9): its Discogs label id or its MBID; a label as a record names it: its name, the
 *  record's catalogue number there, its row's id where one is known, else its reference. The server's (records `labels`). */
import type { LabelRef } from './generated/LabelRef';
import type { LabelOf as LabelChip } from './generated/LabelOf';
export type { LabelRef, LabelChip };
/** A catalogue number as shown: none where there is none, Discogs' "none" too (any case). */
const catnoShown = (c: string | null | undefined): string | null => (c && c.toLowerCase() !== 'none' ? c : null);
/** Its chip: the name, and the catalogue number where there is one ("Warp · WARP123"). */
export const labelChip = (l: LabelChip) => [l.name, catnoShown(l.catno)].filter(Boolean).join(' · ');

/** The labels a record's About shows (F9): its own (`labels`, the server's entries), else the album's label as its files or
 *  page name it, else Discogs'. */
export function aboutLabels(labels: readonly LabelChip[] | null | undefined, text: string | null | undefined, discogs: readonly LabelChip[] | null | undefined): LabelChip[] {
  if (labels?.length) return [...labels];
  if (text) return [{ name: text }];
  return [...(discogs ?? [])];
}
/** How a label in About opens (F9): its page by its row; found or made by its reference first; else not (plain text: a name two
 *  known labels share, or none knows). */
export const labelOpens = (l: LabelChip): 'page' | 'ref' | null => (l.id ? 'page' : l.ref ? 'ref' : null);
/** What finding or making a label's row by its reference sends (`POST /api/labels/open`). */
export type LabelOpenBody = { source: LabelRef['source']; id: string; name: string };
export const labelOpenBody = (l: LabelChip): LabelOpenBody => ({ source: l.ref!.source, id: l.ref!.id, name: l.name });

/** A row of a label's page (C56), as its entity's lists answer it: the record row's shape (LISTS, DEL.5; DC3b.2), generated. */
export type LabelRow = LabelEntry;
export type LabelSource = LabelListRead['source'];
/** A label's sources, in counting order: MusicBrainz first. */
const SOURCES: readonly LabelSource[] = ['musicbrainz', 'discogs'];

/** A label's two lists (LBL.1, F10): what the house has (`had`, by the one had rule, at once) apart from the rest (`not_had`, its
 *  sources' rows), as its entity answers them; none for one forgotten or joined into another. */
export function labelLists(e: Pick<LabelEntity, 'lists'>): { had: LabelRow[]; not_had: LabelRow[] } {
  const of = (name: 'had' | 'not_had') => e.lists.find((l) => l.name === name)?.rows ?? [];
  return { had: of('had'), not_had: of('not_had') };
}
/** Every record of the page, what the house has first. */
export function labelRows(e: Pick<LabelEntity, 'lists'>): LabelRow[] {
  const l = labelLists(e);
  return [...l.had, ...l.not_had];
}

/** Where its sources' lists stand (RLB.4, F1), as a section's read says it (lib/recordPage `sectionPlace`), in the order they
 *  are read: read now (the first source being read named), else whether one answered (read, and nothing said), else why a
 *  source's list is not had. */
export function labelRead(e: Pick<LabelEntity, 'reads'>): ListRead & { answered: boolean } {
  const now = e.reads.find((r) => r.reading);
  return {
    looking: !!now,
    ...(now ? { reading: now.source } : {}),
    answered: e.reads.some((r) => !r.reading && !r.said && r.at != null),
    no_list: e.reads.flatMap((r) => (!r.reading && r.said ? [{ source: r.source, said: r.said }] : [])),
  };
}

/** A label page's header (SB4, LBL.1): the server's line ("3 records in your library": the whole number in the viewer's set, never
 *  the rows read so far); nothing where it has none, or for one gone. */
export const labelHeader = (e: Pick<LabelEntity, 'properties'>): string => e.properties?.line ?? '';

/** The page's picture (LBL.1, T-DC3-18; LVA.4: the server recomputes it): its one picture as the server resolves it, four covers
 *  as a mosaic or one; none: the stand-in. */
export const labelCovers = (e: Pick<LabelEntity, 'properties'>): string[] => (e.properties && !e.properties.picture.stand_in ? e.properties.picture.covers : []);

/** A Go to label (LBL.4) that names a label by a reference alone (`label-open:<source>/<id>`, one the record's kept facts name with
 *  no row yet): what its open by that reference sends, its name as the link names it ("Go to Mo Wax"); null for a label's own
 *  page (`label:la-<n>`). */
export function labelOpenLink(l: { href: string; title: string }): LabelOpenBody | null {
  const m = /^label-open:(discogs|musicbrainz)\/(.+)$/.exec(l.href);
  return m ? { source: m[1] as LabelRef['source'], id: m[2], name: l.title.replace(/^Go to /, '') } : null;
}

/** A row's line: its credit, year, catalogue number, its type where it is not an album, and its editions where several (F12). */
export const rowLine = (r: LabelRow) =>
  [r.credit, r.year ? String(r.year) : null, catnoShown(r.catno), r.type && r.type !== 'Album' ? r.type : null, editionsMark(r.editions)].filter(Boolean).join(' · ');

/** The sources whose lists read on and aren't read now: what "More" asks, one after another, MusicBrainz first. */
export const moreToRead = (e: Pick<LabelEntity, 'reads'>): LabelSource[] => SOURCES.filter((s) => e.reads.some((r) => r.source === s && r.more && !r.reading));

/** Whether a row came from Discogs (its data shown with Discogs' attribution, its terms): one it knows, MusicBrainz not. */
export const fromDiscogs = (rows: readonly LabelRow[]) => rows.some((r) => !r.release_group && (!!r.discogs_master || !!r.discogs_release));

/** What a row opens by (lib/openRecord): its record, else its references; never its names alone. */
export const rowOpenable = (r: LabelRow): Openable => ({
  record: r.id,
  release_group: r.release_group,
  discogs_master: r.discogs_master,
  discogs_release: r.discogs_release,
  title: r.title,
  artist: r.credit,
  year: r.year,
});
