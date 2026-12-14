// 0.19.4 (the owner, 2026-12-11): Home did not undo a search. Its words followed to Home as to any page (0.13: "it should
// switch to a normal search"), and Home, with nothing of its own to find, shows everywhere's results for any words: Home's
// button brought the search back. The owner: "The moment a user is on the home page and starts typing in the search input
// field, the home icon should no longer be highlighted. The search magnifier glass icon should be highlighted now, since the
// home button undoes the search." Home's every button (the navigation's, the bar's, a panel's) leaves the search, its words
// kept with the step for Back; while Home searches, its link is not the current page (the lit magnifier is).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const SRC = fileURLToPath(new URL('../src/', import.meta.url));
const read = (f: string) => readFileSync(join(SRC, f), 'utf8').replace(/\r\n/g, '\n');
const body = (source: string, start: string) => {
  const at = source.indexOf(start);
  assert.ok(at >= 0, `${start} is there`);
  return source.slice(at, source.indexOf('\n  }\n', at) + 4);
};

test('leaving a search for Home keeps it for Back, then empties the words', () => {
  const search = read('lib/globalSearch.svelte.ts');
  const leaves = search.slice(search.indexOf('export function homeLeavesSearch()'));
  assert.ok(search.includes('export function homeLeavesSearch()'), 'globalSearch gives it');
  const fn = leaves.slice(0, leaves.indexOf('\n}\n'));
  assert.ok(fn.includes('rememberSearch()') && fn.indexOf('rememberSearch()') < fn.indexOf("pageView.query = ''"), 'kept for Back, then gone');
});

test("Home's every button leaves the search", () => {
  const app = read('App.svelte');
  for (const handler of ['function samePage(', 'function barTap(']) {
    const fn = body(app, handler);
    assert.ok(fn.includes("if (id === 'home') homeLeavesSearch();"), `${handler} leaves it for Home`);
  }
  const view = read('lib/PlaylistView.svelte');
  assert.equal(view.match(/onclick=\{goHome\}/g), null, "a panel's Home never goes without it");
  assert.equal(view.match(/onclick=\{\(\) => \(homeLeavesSearch\(\), goHome\(\)\)\}/g)?.length, 2, "a panel's two Home buttons");
});

test('while Home searches, its link is not the current page', () => {
  const app = read('App.svelte');
  assert.ok(app.includes("const current = (id: string) => page === id && !(id === 'home' && pageView.query.trim() !== '');"), 'one rule');
  assert.equal(app.match(/aria-current=\{page === p\.id \? 'page' : undefined\}/g), null, 'no link says it by itself');
  assert.equal(app.match(/aria-current=\{current\(p\.id\) \? 'page' : undefined\}/g)?.length, 5, "the navigation's, its foot's, the bar's and More's");
});
