// A label in the page's one cache (SCENARIOS-DC3 D1, LBL.1, LVA.1; DOMAIN-CORE §13): every label the page shows by its id is one
// entry under ['label', id, epoch], its one answer as `GET /api/labels/la-<n>?from=` gives it (the generated `LabelEntity`), kept
// current by the live channel's `changed { store: "catalogue", rev, ids: [la-<n>] }` (app/events.rs `labels_told`) and its burst
// (`stale: "label"`). One joined into another names it (`{ is: "merged", into }`); one forgotten is its tombstone. The server is a
// stand-in here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';
import type { LabelEntity } from '../../src/lib/generated/LabelEntity';
import type { LabelIs } from '../../src/lib/generated/LabelIs';

async function tryImport<T>(path: string): Promise<T | null> {
  try {
    return (await import(path)) as T;
  } catch {
    return null;
  }
}
const kinds = await import('../../src/lib/entityCache.ts');
const labelsMod = await tryImport<Record<string, any>>('../../src/lib/labelCache.ts');
const src = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const settle = async () => {
  for (let i = 0; i < 20; i++) await new Promise((go) => setImmediate(go));
};

const EPOCH = 'alice|User|Full|music';
function label(id: string, f: { rev: number; title?: string; is?: LabelIs; into?: string; words?: string }): LabelEntity {
  const is = f.is ?? 'known';
  return {
    class: 'label',
    id,
    rev: f.rev,
    epoch: EPOCH,
    ...(is === 'known'
      ? { properties: { name: f.title ?? 'Warp', namesakes: false, title: f.title ?? 'Warp', references: [], picture: { covers: [], stand_in: true }, count: 0, favorite: false } }
      : {}),
    state: { is, words: f.words ?? (is === 'forgotten' ? 'That label is gone' : ''), ...(f.into ? { into: f.into } : {}) },
    actions: [],
    sections: [],
    lists: [],
    reads: [],
    links: [],
  };
}
/** The stand-in server for labels: what it answers now per id, and every ask with its place. */
function server() {
  assert.ok(labelsMod?.LabelCache, 'lib/labelCache.ts: the label kind of the one cache');
  const asks: { id: string; from: string }[] = [];
  const now = new Map<string, LabelEntity>();
  const cache = new labelsMod.LabelCache(
    (id: string, place: { from: string }) => {
      asks.push({ id, from: place.from });
      const e = now.get(id);
      return e ? Promise.resolve(e) : Promise.reject(new Error('404 That label is gone'));
    },
    (e: unknown) => (e instanceof Error && e.message.startsWith('404 ') ? e.message.slice(4) : null),
  );
  return { cache, asks, now };
}
function shown(cache: any, id: string, from = 'label') {
  const all: any[] = [];
  const stop = cache.watch(id, { from }, (s: unknown) => void all.push(s));
  return { all, stop, get: () => all[all.length - 1] };
}

test("D1: labels join the one cache: an id's kind by its prefix, `la-` a label's", () => {
  for (const [id, kind] of [
    ['la-301', 'label'],
    ['la-1', 'label'],
    ['al-42', 'record'],
    ['ar-231', 'artist'],
    ['lab-1', null],
  ] as const)
    assert.equal(kinds.kindOf(id), kind, id);
  const grouped = kinds.byKind([
    { id: 'la-301', op: 'changed' },
    { id: 'ar-231', op: 'changed' },
    { id: 'la-306', op: 'merged', into: 'la-301' },
  ]);
  assert.deepEqual(grouped.get('label' as never)?.map((x) => x.id), ['la-301', 'la-306']);
});

test("D1: a label's page, its sheet and a search row read one entry by place; a change told reads it once more", async () => {
  const s = server();
  s.now.set('la-301', label('la-301', { rev: 100 }));
  const a = shown(s.cache, 'la-301');
  const b = shown(s.cache, 'la-301');
  await settle();
  assert.equal(a.get().entity?.properties?.title, 'Warp');
  assert.deepEqual(s.asks, [{ id: 'la-301', from: 'label' }], 'one request for both, from its place');
  s.now.set('la-301', label('la-301', { rev: 140, title: 'Warp Records' }));
  kinds.onChanged({ label: s.cache } as never, { store: 'catalogue', rev: 140, ids: [{ id: 'la-301', op: 'changed' }] }, () => {});
  await settle();
  assert.equal(s.asks.length, 2);
  for (const w of [a, b]) assert.equal(w.get().entity?.properties?.title, 'Warp Records');
  // A burst: every label stale (`stale: "label"`), what shows read again.
  kinds.onChanged({ label: s.cache } as never, { store: 'catalogue', rev: 150, stale: 'label' }, () => {});
  await settle();
  assert.equal(s.asks.length, 3, 'a burst of labels reads what shows again');
  a.stop();
  b.stop();
});

test('D1, LVA.3: a merged label names the one it went into, never shown as current; a forgotten one its tombstone', async () => {
  const s = server();
  s.now.set('la-306', label('la-306', { rev: 160, is: 'merged', into: 'la-301' }));
  s.now.set('la-301', label('la-301', { rev: 160 }));
  s.now.set('la-313', label('la-313', { rev: 170, is: 'forgotten', words: 'That label is no longer here' }));
  const moved: [string, string][] = [];
  s.cache.onMove((from: string, to: string) => void moved.push([from, to]));
  const m = shown(s.cache, 'la-306');
  const f = shown(s.cache, 'la-313');
  await settle();
  assert.equal(m.get().id, 'la-301');
  assert.equal(m.get().entity?.id, 'la-301');
  assert.deepEqual(moved, [['la-306', 'la-301']]);
  assert.equal(f.get().gone, 'That label is no longer here');
  assert.equal(f.get().entity, null);
  m.stop();
  f.stop();
});

test("D1: the page's binding: one label cache read by GET /api/labels/la-<n>, told by kind, a label as a component reads it", () => {
  const binding = src('lib/cache.svelte.ts');
  assert.match(binding, /export const labels = new LabelCache\(getLabel, goneOf\);/);
  assert.match(binding, /onChanged\(\{ record: records, artist: artists, label: labels \}/, 'told by kind');
  assert.match(binding, /export function labelEntityOf\(/);
  assert.match(src('lib/entityCache.ts'), /\['la-', 'label'\]/);
  assert.match(src('lib/labelCache.ts'), /import type \{ LabelEntity \} from '\.\/generated\/LabelEntity';/);
});

test("D1: search's label rows are the label's by its id, through the one cache; the record sheet's Go to label opens its page, by its reference first where it has no id", () => {
  const results = src('lib/GlobalResults.svelte');
  assert.match(results, /const foundLabels = labelsOf\(\(\) => shownItems\.flatMap\(\(x\) => labelOf\(x\.subject\) \?\? \[\]\)\);/);
  const sheet = src('lib/sheet/Record.svelte');
  assert.match(sheet, /const byRef = labelOpenLink\(l\);/, "a label's link by its reference (`label-open:<source>/<id>`)");
  assert.match(sheet, /if \(byRef\) return void openLabelByRef\(byRef\)\.then\(\(\{ id \}\) => viewOver\(labelSubject\(id\)\)/);
});
