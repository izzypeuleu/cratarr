// A label's page (W11, C56; lib/labelPage), on the label's one entity (SCENARIOS-DC3 LBL.1, D1: `GET /api/labels/la-<n>`, its type
// generated, `LabelEntity`): its subject in the panel, a record's label chip, its two lists (LISTS' rows: `id`, `credit`, `type`, at
// the place `label`, kind `record`), a row's line, what "More" reads on, Discogs credited where its rows came from it, the page's
// picture and header (the server's), and a row opened by its record or its references with the label.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { LabelEntity } from '../src/lib/generated/LabelEntity';
import type { LabelEntry } from '../src/lib/generated/LabelEntry';
import type { LabelListRead } from '../src/lib/generated/LabelListRead';

const page = (await import('../src/lib/labelPage.ts')) as Record<string, unknown> & typeof import('../src/lib/labelPage.ts');
const { labelChip, labelOf, labelSubject, fromDiscogs } = page;
const { sectionPlace } = await import('../src/lib/recordPage.ts');
const { when } = await import('../src/lib/settings/when.ts');
const { howToOpen } = await import('../src/lib/openRecord.ts');

/** A function of lib/labelPage's, or a failure on this line where it isn't there. */
function fn<T>(name: string): T {
  assert.equal(typeof page[name], 'function', `lib/labelPage.${name}`);
  return page[name] as T;
}
const row = (r: Partial<LabelEntry> = {}): LabelEntry => ({ title: 'Selected Ambient Works 85-92', credit: 'Aphex Twin', had: false, ...r });
const read = (r: Partial<LabelListRead> & Pick<LabelListRead, 'source'>): LabelListRead => ({ reading: false, more: false, ...r });
/** `la-301` Warp as `label_entity` answers it (LBL.1). */
function warp(f: { had?: LabelEntry[]; not_had?: LabelEntry[]; reads?: LabelListRead[]; covers?: string[]; line?: string; count?: number } = {}): LabelEntity {
  const had = f.had ?? [row({ title: 'Had One', had: true, id: 'al-331', cover: '/c/h1' }), row({ title: 'Had Two', had: true, id: 'al-332' })];
  const notHad = f.not_had ?? [row({ title: 'Not Had', cover: '/c/n1', release_group: 'g1' })];
  return {
    class: 'label',
    id: 'la-301',
    rev: 100,
    epoch: 'alice|User|Full|',
    properties: {
      name: 'Warp',
      namesakes: false,
      title: 'Warp',
      references: [],
      picture: { covers: f.covers ?? ['/c/h1'], stand_in: !(f.covers ?? ['/c/h1']).length },
      count: f.count ?? had.length,
      ...(f.line !== undefined ? { line: f.line } : { line: `${had.length} records in your library` }),
      favorite: false,
    },
    state: { is: 'known', words: '' },
    actions: [],
    sections: [],
    lists: [
      { name: 'had', title: 'In your library', place: 'label', kind: 'record', rows: had },
      { name: 'not_had', title: 'Not in your library', place: 'label', kind: 'record', rows: notHad },
    ],
    reads: f.reads ?? [read({ source: 'musicbrainz', at: 1 }), read({ source: 'discogs', at: 1 })],
    links: [],
  };
}
const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("a label's subject, and back; nothing else is a label", () => {
  assert.equal(labelSubject('la-5'), 'label:la-5');
  assert.equal(labelOf(labelSubject('la-5')), 'la-5');
  for (const other of ['label:Warp', 'label:', 'album:cratarr/al-5', 'crate:label:Warp', null]) assert.equal(labelOf(other), null, String(other));
});

test("a record's label chip names its catalogue number where it has one", () => {
  assert.equal(labelChip({ id: 'la-5', name: 'Warp', catno: 'WARP123' }), 'Warp · WARP123');
  assert.equal(labelChip({ id: 'la-5', name: 'Warp' }), 'Warp');
  assert.equal(labelChip({ id: 'la-5', name: 'Warp', catno: 'none' }), 'Warp');
});

// ---- D1: the label's one entity

test("D1: a label's two lists are the entity's, in LISTS' rows (`id`, `credit`, `type`), what the house has first", () => {
  const lists = fn<(e: LabelEntity) => { had: LabelEntry[]; not_had: LabelEntry[] }>('labelLists');
  const rows = fn<(e: LabelEntity) => LabelEntry[]>('labelRows');
  const e = warp();
  assert.deepEqual(lists(e).had.map((r) => r.title), ['Had One', 'Had Two']);
  assert.deepEqual(lists(e).not_had.map((r) => r.title), ['Not Had']);
  assert.deepEqual(rows(e).map((r) => r.title), ['Had One', 'Had Two', 'Not Had']);
  // A forgotten or merged label answers no lists' rows to show.
  assert.deepEqual(lists({ ...e, lists: [] }), { had: [], not_had: [] });
  assert.match(source('labelPage.ts'), /import type \{ LabelEntry \} from '\.\/generated\/LabelEntry';/, "the row is the generated LabelEntry, never a hand-written copy");
  assert.match(source('labelPage.ts'), /export type LabelRow = LabelEntry;/);
});

test("D1: a row says its credit, year, catalogue number, its type where it is not an album, and its editions", () => {
  const line = fn<(r: LabelEntry) => string>('rowLine');
  assert.equal(line(row({ year: 1992, catno: 'AMB 3922', type: 'Album' })), 'Aphex Twin · 1992 · AMB 3922');
  assert.equal(line(row({ type: 'EP' })), 'Aphex Twin · EP');
  assert.equal(line(row({ year: 2012, editions: 2 })), 'Aphex Twin · 2012 · 2 editions');
});

test("Discogs' \"none\" is no catalogue number, on a row as on a record's label chip (0.19.8: \"Marumari · 1999 · none\")", () => {
  const line = fn<(r: LabelEntry) => string>('rowLine');
  assert.equal(line(row({ credit: 'Marumari', year: 1999, catno: 'none' })), 'Marumari · 1999');
  assert.equal(line(row({ credit: 'Marumari', year: 1999, catno: 'None' })), 'Marumari · 1999', 'any case');
  assert.equal(labelChip({ name: 'Cunsanto', catno: 'NONE' }), 'Cunsanto');
  assert.equal(line(row({ credit: 'Marumari', year: 1999, catno: 'CUN 001' })), 'Marumari · 1999 · CUN 001');
});

test('D1: a row opens its record (`id`), else is opened by its references and tied to the label', () => {
  const openable = fn<(r: LabelEntry) => import('../src/lib/openRecord.ts').Openable>('rowOpenable');
  assert.deepEqual(howToOpen(openable(row({ id: 'al-9', release_group: 'g1' })), 'la-5'), { record: 'al-9' });
  assert.deepEqual(howToOpen(openable(row({ discogs_release: 99, year: 1992 })), 'la-5'), {
    open: { discogs_release: 99, title: 'Selected Ambient Works 85-92', artist: 'Aphex Twin', year: 1992, label: 'la-5' },
  });
});

test("D1: More reads on each source whose list does and isn't read now, MusicBrainz first", () => {
  const more = fn<(e: LabelEntity) => string[]>('moreToRead');
  assert.deepEqual(more(warp({ reads: [read({ source: 'discogs', more: true }), read({ source: 'musicbrainz', more: true })] })), ['musicbrainz', 'discogs']);
  assert.deepEqual(more(warp({ reads: [read({ source: 'musicbrainz', more: false }), read({ source: 'discogs', more: true })] })), ['discogs']);
  assert.deepEqual(more(warp({ reads: [read({ source: 'discogs', more: true, reading: true })] })), [], 'one read now is not asked again');
});

test("D1: Not in your library from the entity's reads: the loader naming what is read, then its rows, or why in F1's words", () => {
  const listRead = fn<(e: LabelEntity) => import('../src/lib/api.ts').ListRead>('labelRead');
  const none = { not_had: [] as LabelEntry[] };
  assert.deepEqual(sectionPlace(listRead(warp({ ...none, reads: [read({ source: 'discogs', reading: true })] })), 0, when), { reading: 'Reading Discogs…' });
  assert.equal(sectionPlace(listRead(warp()), 1, when), 'rows');
  assert.deepEqual(sectionPlace(listRead(warp({ ...none, reads: [read({ source: 'discogs', said: 'unanswered' })] })), 0, when), { line: "No list: Discogs didn't answer" });
  assert.deepEqual(sectionPlace(listRead(warp({ ...none, reads: [read({ source: 'musicbrainz', said: 'off' })] })), 0, when), { line: 'No list: MusicBrainz is switched off' });
});

test("Not in your library once a source answered: nothing, whatever another didn't (the owner, 2026-12-20, by question)", () => {
  // Cunsanto (0.19.8): Discogs answered, its one release had; MusicBrainz didn't answer, and the section said "No list:
  // MusicBrainz didn't answer". The owner: "if there is a source for a label, then another source not answering is no reason to be
  // suspicious about unknown content."
  const listRead = fn<(e: LabelEntity) => import('../src/lib/api.ts').ListRead>('labelRead');
  const none = { not_had: [] as LabelEntry[] };
  const answered = read({ source: 'discogs', at: 1_766_000_000 });
  assert.equal(sectionPlace(listRead(warp({ ...none, reads: [answered, read({ source: 'musicbrainz', said: 'unanswered' })] })), 0, when), null);
  assert.equal(sectionPlace(listRead(warp({ ...none, reads: [answered, read({ source: 'musicbrainz', said: 'off' })] })), 0, when), null);
  // Not read yet is no answer: the one that failed is said.
  assert.deepEqual(sectionPlace(listRead(warp({ ...none, reads: [read({ source: 'discogs' }), read({ source: 'musicbrainz', said: 'unanswered' })] })), 0, when), {
    line: "No list: MusicBrainz didn't answer",
  });
  // None answered: in the order they were read, never MusicBrainz first by its name.
  const both = [read({ source: 'discogs', said: 'unanswered' }), read({ source: 'musicbrainz', said: 'unanswered' })];
  assert.deepEqual(sectionPlace(listRead(warp({ ...none, reads: both })), 0, when), { line: "No list: Discogs and MusicBrainz didn't answer" });
});

test("D1: Discogs is credited where a row came from it, not for MusicBrainz's", () => {
  assert.equal(fromDiscogs([row({ release_group: 'g1' })]), false);
  assert.equal(fromDiscogs([row({ release_group: 'g1', discogs_master: 4 })]), false, 'a record MusicBrainz knows too');
  assert.equal(fromDiscogs([row({ release_group: 'g1' }), row({ discogs_release: 99 })]), true);
});

test("D1, LBL.1, SB4: the page's picture and header are the server's (its `picture`, its `line`), never worked out from the rows", () => {
  const covers = fn<(e: LabelEntity) => string[]>('labelCovers');
  const header = fn<(e: LabelEntity) => string>('labelHeader');
  assert.deepEqual(covers(warp({ covers: ['/c/1', '/c/2', '/c/3', '/c/4'] })), ['/c/1', '/c/2', '/c/3', '/c/4']);
  assert.deepEqual(covers(warp({ covers: [] })), [], 'the stand-in');
  assert.equal(header(warp({ line: '3 records in your library' })), '3 records in your library');
  // SB4.2: More reads the next hundred: the server's whole number, never the rows read so far.
  const many = Array.from({ length: 112 }, () => row());
  assert.equal(header(warp({ not_had: many, line: '2 records in your library' })), '2 records in your library');
  const none = warp();
  delete none.properties!.line;
  assert.equal(header(none), '', 'none had: no count, never "0"');
  assert.equal(header({ ...none, properties: undefined }), '', 'a forgotten label: none');
  assert.doesNotMatch(source('labelPage.ts'), /export function labelCount|recordsWord/, 'no page-side count');
});

test("LBL.4: a Go to label's link: by its id the label's page; by a reference alone (`label-open:<source>/<id>`) its open by it, named as the link names it", () => {
  const byRef = fn<(l: { href: string; title: string }) => { source: string; id: string; name: string } | null>('labelOpenLink');
  assert.equal(byRef({ href: 'label:la-301', title: 'Go to Warp' }), null, 'opened as any label');
  assert.deepEqual(byRef({ href: 'label-open:discogs/L9', title: 'Go to Mo Wax' }), { source: 'discogs', id: 'L9', name: 'Mo Wax' });
  assert.deepEqual(byRef({ href: 'label-open:musicbrainz/0f1e', title: 'Go to Leaving Records' }), { source: 'musicbrainz', id: '0f1e', name: 'Leaving Records' });
  assert.equal(byRef({ href: 'label-open:bandcamp/x', title: 'Go to X' }), null, 'only the two sources a label is opened by');
});

test('D1: api.ts reads the label as its entity by its place, opens it by POST, and hearts it by its id; `?more=` is gone', () => {
  const api = source('api.ts');
  assert.match(api, /export const getLabel = \(id: string, place: \{ from: string \}\) =>\s*quietly<import\('\.\/generated\/LabelEntity'\)\.LabelEntity>\(`\/api\/labels\/\$\{encodeURIComponent\(id\)\}\?\$\{new URLSearchParams\(\{ from: place\.from \}\)\}`\);/);
  assert.doesNotMatch(api, /\/api\/labels\/\$\{encodeURIComponent\(id\)\}\$\{more/, 'no `?more=` on the GET');
  assert.match(api, /export const openLabel = \(label: string, more\?: [^=]*\) =>\s*post<OpenLabelAnswer>\('\/api\/labels\/open', more \? \{ label, more \} : \{ label \}\);/);
  assert.match(source('generated/OpenLabelAnswer.ts'), /export type OpenLabelAnswer = \{ id: string, task: Task \| null, \};/, 'its id, and the task reading it');
  assert.match(api, /export const favoriteLabel = \(id: string, on: boolean\) =>\s*later<Applied<LabelFavoriteAnswer>>\(`\/api\/labels\/\$\{encodeURIComponent\(id\)\}\/favorite\?on=\$\{on\}`/);
  assert.match(source('generated/LabelFavoriteAnswer.ts'), /export type LabelFavoriteAnswer = \{ favorite: boolean, \};/, 'its heart as it stands');
});

test("D1: LabelBody draws the entity's lists, In your library at once and apart; its open is a POST, its More a POST; no GET of its own", () => {
  const body = source('LabelBody.svelte');
  assert.match(body, /entity: LabelEntity;/, 'the generated entity');
  assert.match(body, /const lists = \$derived\(labelLists\(entity\)\);/);
  // 0.19.2: each list through its own funnel (the server's `{ kind: 'label', id, had }`).
  assert.match(body, /const had = \$derived\(lists\.had\.filter\(keep\)\.filter\(passes\(hadPass\)\)\);/);
  assert.match(body, /const notHad = \$derived\(lists\.not_had\.filter\(keep\)\.filter\(passes\(notHadPass\)\)\);/);
  assert.match(body, /\{#if had\.length \|\| \(lists\.had\.length && filtersOn\(LABEL_HAD\)\)\}\s*<section aria-label="In your library">\s*<SectionHead title="In your library" onfilter=/);
  assert.match(body, /searching \? \(notHad\.length \? 'rows' : null\) : filtersOn\(LABEL_NOT_HAD\) && lists\.not_had\.length && !notHad\.length \? FILTERED : sectionPlace\(labelRead\(entity\), notHad\.length\)/);
  assert.ok(body.indexOf('<section aria-label="In your library">') < body.indexOf('<section aria-label="Not in your library">'), 'what you have first');
  assert.match(body, /setContext\(HOLD, undefined\);/, "the first section is never held back by the second one's read");
  assert.doesNotMatch(body, /getLabel\(/, 'the page reads it through the one cache');
  assert.match(body, /openLabel\(entity\.id\)/, "the label's open (`POST /api/labels/open { label }`)");
  assert.match(body, /openLabel\(e\.id, source\)/, "More: that source's next hundred (`{ label, more }`)");
});

test('D1: the panel shows the label from the one cache: its title, its picture and its header line, the tombstone where it is gone', () => {
  const view = source('PlaylistView.svelte');
  assert.match(view, /const labelShown = labelEntityOf\(\(\) => \(label \? \{ id: label, place: LABEL_PLACE \} : null\)\);/);
  assert.match(view, /if \(label\) return labelEntity \? labelHeader\(labelEntity\) : '';/);
  assert.match(view, /\{:else if label && labelShown\.shown\?\.gone\}\s*<Notice text=\{labelShown\.shown\.gone\} \/>/);
  assert.match(view, /<LabelBody entity=\{labelEntity\} searching=\{own\} \/>/);
  assert.doesNotMatch(view, /getLabel\(/);
});
