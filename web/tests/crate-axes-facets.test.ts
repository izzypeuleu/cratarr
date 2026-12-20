// Disjunctive facets in the crate editor (the owner, 2026-12-08, from 0.19.0's staging hour: Hip Hop chosen, the Style chips counted
// the whole library, Downtempo first): its axes are asked with its conditions that judge, and asked again when those change; the
// axes shown stay while they are recounted.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { axesAsked } = await import('../src/lib/crateAxes.ts');
const source = (file: string) => readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const any = (axis: string, ...values: string[]) => ({ axis, not: false, value: { kind: 'any_of' as const, values } });

test('the conditions the axes count over: on, asking something, judging each track', () => {
  const hipHop = any('genre', 'Hip Hop');
  const not = { ...any('style', 'Downtempo'), not: true };
  const muted = { ...any('mood', 'Happy'), enabled: false };
  const empty = any('label');
  const like = { axis: 'like', not: false, value: { kind: 'like' as const, of: ['so-1'], count: 50 } };
  assert.deepEqual(axesAsked([hipHop, not, muted, empty, like] as never), [hipHop, not]);
  assert.deepEqual(axesAsked([]), []);
});

test('the axes are asked with them, again when they change, the axes shown kept meanwhile', () => {
  const api = source('lib/api.ts');
  assert.match(api, /export const getCrateAxes = \(source\?: string, without\?: string\[\], off: readonly string\[\] = \[\], conditions: readonly Condition\[\] = \[\]\) =>/);
  assert.match(api, /if \(conditions\.length\) q\.set\('filter', JSON\.stringify\(conditions\)\);/);
  const editor = source('lib/CrateEditor.svelte');
  assert.match(editor, /const counted = \$derived\(JSON\.stringify\(axesAsked\(conditions\)\)\);/);
  assert.match(editor, /const \[key, without, rowsOff, source, n\] = \[counted, hiddenLibraries\(\), off, prefs\.source \|\| undefined, \+\+asked\];[\s\S]*getCrateAxes\(source, without, rowsOff, JSON\.parse\(key\)\)\.then\(\s*\(a\) => n === asked && \(axes = a\)/);
  assert.doesNotMatch(editor, /axes = null/, 'the axes shown stay while recounted');
});

// The Filter sheet follows (the owner, 2026-12-11, by question): its axes asked with its conditions that judge, and again when they
// change; the axes shown kept meanwhile.
test("the Filter sheet asks its list's axes with its conditions, again when they change", () => {
  const sheet = source('lib/FilterSheet.svelte');
  assert.match(sheet, /const judging = \$derived\(JSON\.stringify\(axesAsked\(filter\.conditions\)\)\);/);
  assert.match(sheet, /const conditions: Condition\[\] = JSON\.parse\(judging\);/);
  assert.match(sheet, /getCrateAxes\(prefs\.source \|\| undefined, hiddenLibraries\(\), \[\], conditions\)/);
  assert.match(sheet, /filterList\(at\.list, conditions, at\.source, without\)\.then\(\(f\) => f\.axes, whole\)/);
});
