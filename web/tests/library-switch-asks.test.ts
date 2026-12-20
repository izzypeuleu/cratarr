// A library switched off reaches every open count and list (the repository audit of 2026-12-10, item 5; the rule: every
// count, list and play uses only the libraries switched on). What a view is asked by, the library mode's source and the
// libraries switched off (lib/listFilter's hiddenLibraries), is read where its effect is followed, so a switch asks again
// from the first page, and every page after it is asked by the same. Read in a timer, they were not followed: the crate
// preview's count and first page kept a library switched off while its next pages left it out, global search's results
// kept it until the words changed, and so did the crate's profile.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("the crate preview's count, first page and next pages are asked by the libraries and the source in its key", () => {
  const results = read('CrateResults.svelte');
  assert.match(results, /const key = \$derived\(JSON\.stringify\(\[conditions, off, prefs\.source \|\| null, hiddenLibraries\(\) \?\? null\]\)\);/, 'its key without them');
  assert.equal(results.match(/const \[c, rows, source, without\] = JSON\.parse\(k\);/g)?.length, 2, 'its first page and its next ones by the key');
  assert.doesNotMatch(results, /previewCrate\(c, PAGE, prefs\.source/, 'a page asked by the source as it is now');
});

test("the crate's profile and its axes are asked by the libraries and the source read where they are followed", () => {
  const editor = read('CrateEditor.svelte');
  assert.match(editor, /const \[open, k, rows, source, without\] = \[profileOpen, JSON\.stringify\(conditions\), off, prefs\.source \|\| undefined, hiddenLibraries\(\)\];/, 'the profile');
  assert.match(editor, /previewCrate\(JSON\.parse\(k\), 1, source, \{ without, off: rows, profile: true \}\)/, "the profile's ask");
  assert.match(editor, /getCrateAxes\(source, without, rowsOff, JSON\.parse\(key\)\)/, 'the axes');
});

test("global search's results and Show all are asked again as a library is switched, each page by the same", () => {
  const search = read('globalSearch.svelte.ts');
  assert.match(search, /const without = hiddenLibraries\(\);[^]*?const kept = foundKept\.get\(keptKey\(without, q\)\);[^]*?search\(q, KINDS, EACH, 0, without\)/, 'its results');
  assert.match(search, /const kept = allKept\.get\(keptKey\(hiddenLibraries\(\), q, kind\)\);/, 'Show all');
  assert.match(search, /const without = hiddenLibraries\(\);[^]*?search\(q, \[kind as SearchKind\], PAGE, have\.length, without\)/, "Show all's pages");
  assert.match(search, /if \(!fresh && now !== was\) return;/, "a next page onto the list it was asked for only");
});
