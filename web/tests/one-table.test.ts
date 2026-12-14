// 0.19's one table for every order and column (docs/versions/0.19.md): every list's orders and columns are the one table's
// (server/rules/src/lists.rs, written to shared/lists.json, the page's copy lib/lists.ts), never a list of the page's own.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';

const shared = (f: string) => JSON.parse(readFileSync(new URL(`../../shared/${f}`, import.meta.url), 'utf8'));
type Row = { key: string; word: string; down: boolean };
const table = shared('lists.json') as { kinds: { kind: string; orders: Row[] }[]; places: { place: string; kind: string; own?: Row }[] };
/** A kind's orders as the page's order fields: its key, its word, and `most` where the table starts it most first. */
const fieldsOf = (kind: string) =>
  table.kinds.find((k) => k.kind === kind)!.orders.map((o) => ({ value: o.key, label: o.word, ...(o.down ? { most: true } : {}) }));

const { PLAYLIST_ORDERS } = await import('../src/lib/playlistOrder.ts');

test("T1, T2: the Playlists page's orders are the table's, Tracks most first", () => {
  assert.deepEqual(PLAYLIST_ORDERS, fieldsOf('playlist'), "the playlist kind's orders, word for word");
  assert.equal(PLAYLIST_ORDERS.find((o) => o.value === 'tracks')?.most, true, 'Tracks starts with the biggest');
});

type Place = { place: string; kind: string; own?: Row; offers?: string[] };
const { LIST_ORDERS } = await import('../src/lib/playlistOrder.ts');
const prefsSource = readFileSync(new URL('../src/lib/prefs.svelte.ts', import.meta.url), 'utf8');

test('T3: Add to playlist offers what it knows, Name, Tracks and Ticked first, as the table says', () => {
  const place = (table.places as Place[]).find((p) => p.place === 'add_to_playlist')!;
  const rows = [...table.kinds.find((k) => k.kind === place.kind)!.orders, ...(place.own ? [place.own] : [])];
  const offered = (place.offers ?? []).map((key) => rows.find((r) => r.key === key)!).map((o) => ({ value: o.key, label: o.word, ...(o.down ? { most: true } : {}) }));
  assert.deepEqual(LIST_ORDERS, offered, "the place's offers, word for word");
  assert.deepEqual(LIST_ORDERS.map((o) => o.label), ['Name', 'Tracks', 'Ticked first']);
  assert.equal(LIST_ORDERS.find((o) => o.value === 'tracks')?.most, true, 'Tracks starts with the biggest');
});

test("T4: a remembered order the place doesn't offer reads as its default, Ticked first", () => {
  assert.match(prefsSource, /const LIST_ORDERS = placeKeysOf<PlaylistOrderKey>\('add_to_playlist'\);/, "the saved order checked against the place's offers");
  assert.match(prefsSource, /listOrder: 'playing',/, 'Ticked first by default');
});

/** Each list of orders or columns the page writes for itself, as `file: name`: order fields, columns, an order type's keys, and a
 *  map from a column to the order it stands for. */
function ownLists(): string[] {
  const src = new URL('../src/', import.meta.url);
  const shapes = [
    /(?:const|let)\s+(\w+)\s*:\s*OrderField<[^>]*>\[\]\s*=\s*\[\s*[^\]\s]/g,
    /(?:const|let)\s+(\w+)\s*:\s*[^=\n]*Column\[\][^=\n]*=\s*[[{]\s*[^\]}\s]/g,
    /(?:const|let)\s+(\w+)\s*:\s*(?:readonly\s+)?\w*Order\w*\[\]\s*=\s*\[\s*[^\]\s]/g,
    /(?:const|let)\s+(\w+)\s*:\s*(?:Partial|Readonly)<Record<string,\s*\w*Order\w*>>\s*=\s*\{/g,
  ];
  const found: string[] = [];
  for (const file of readdirSync(src, { recursive: true }) as string[]) {
    const path = file.replace(/\\/g, '/');
    if (!/\.(ts|svelte)$/.test(path) || path.startsWith('lib/generated/') || path === 'lib/lists.ts') continue;
    const text = readFileSync(new URL(path, src), 'utf8');
    for (const shape of shapes) for (const m of text.matchAll(shape)) found.push(`${path}: ${m[1]}`);
  }
  return found.sort();
}

/** The lists the page still writes for itself, each with why; the list only shrinks. */
const KNOWN: Record<string, string> = {
  'lib/crateRecords.ts: RECORD_FIELDS': "R1: a crate's records asked by the record kind's type, after A crate's panel as the Library (Lane B)",
  'lib/crateRecords.ts: RECORD_ORDER_KEYS': "R1: a crate's records asked by the record kind's type, after A crate's panel as the Library (Lane B)",
  'lib/crateRecords.ts: RECORD_COLUMNS': "R1: a crate's records asked by the record kind's type, after A crate's panel as the Library (Lane B)",
};

test('G1: no list of orders or columns of its own: every one is the table\'s', () => {
  const lists = ownLists();
  assert.deepEqual(lists.filter((l) => !(l in KNOWN)), [], 'written outside the one table (server/rules/src/lists.rs, lib/lists)');
  assert.deepEqual(Object.keys(KNOWN).filter((k) => !lists.includes(k)), [], 'gone: strike it from the known ones');
});

type ReadRow = Row & { reads?: 'use' | 'facts' };
const { BY_FACTS } = await import('../src/lib/playlistOrder.ts');
const pageViewSource = readFileSync(new URL('../src/lib/pageView.svelte.ts', import.meta.url), 'utf8');

test('what an order reads is the table\'s: Use\'s orders and the playlists\' orders by facts', () => {
  const reading = (kind: string, reads: string) => (table.kinds.find((k) => k.kind === kind)!.orders as ReadRow[]).filter((o) => o.reads === reads).map((o) => o.key);
  assert.deepEqual(reading('record', 'use'), ['plays', 'played', 'rating']);
  assert.deepEqual([...BY_FACTS], reading('playlist', 'facts'), "the playlists' orders by facts");
  assert.match(pageViewSource, /export const USE_ORDERS = orderKeysReading<RecordOrderKey>\('record', 'use'\);/, "Use's orders, the table's");
});

type ColumnRow = { id: string; word: string; width: number; end?: boolean; grow?: boolean; order?: string };
const listsModule: { COLUMNS?: unknown } = await import('../src/lib/lists.ts');
const COLUMNS = listsModule.COLUMNS;

test("C1-C3: every list's columns are the table's, under the key they were saved as; Quality's id is its order's", () => {
  const kinds = table.kinds as { kind: string; columns?: { saved_as: string; list: ColumnRow[] } }[];
  const tabled = Object.fromEntries(
    kinds.filter((k) => k.columns).map((k) => [k.columns!.saved_as, k.columns!.list.map((c) => ({ id: c.id, label: c.word, width: c.width, ...(c.end ? { end: true } : {}), ...(c.grow ? { grow: true } : {}), ...(c.order ? { order: c.order } : {}) }))]),
  );
  assert.deepEqual(Object.keys(tabled).sort(), ['albums', 'composers', 'playlists', 'tracks'], 'the four lists with columns, as saved');
  assert.ok(COLUMNS, "lib/lists: each list's columns, as saved");
  assert.deepEqual(COLUMNS, tabled, "the page's columns, the table's");
  assert.ok(tabled.albums.some((c) => c.id === 'quality' && c.order === 'quality'), 'the Quality column moved once: `quality`');
});
