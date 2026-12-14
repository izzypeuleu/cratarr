// 0.19.4 (the owner, 2026-12-11, from the phone): "When clicking on the globe icon with the search field containing input should
// create a new history entry so that after clicking on the search result in the global search, using the back function goes
// back to the global search." And: "when using back in the global search, right after pressing the global icon to open it, it
// does not close the global search." The globe only set the scope (lib/ContentControls), and a search kept on a step came back
// only on coming from another page: a result opened in the panel over the same page closed onto it with the words gone, and
// back after the globe left the page. The globe tapped while the search has words is a step of the history, marked as the
// globe's: back from a result it opened brings everywhere's results again, back once more the page's own; back right after
// it closes everywhere's results onto the page's.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { backTo } from '../src/lib/searchStep.ts';

const LIB = fileURLToPath(new URL('../src/lib/', import.meta.url));
const read = (f: string) => readFileSync(join(LIB, f), 'utf8').replace(/\r\n/g, '\n');
const everywhere = { q: 'air', scope: 'everywhere' as const };
const own = { q: 'air', scope: 'page' as const };

test('back to another page brings its search, as before', () => {
  assert.equal(backTo(own, false, false, ''), 'all');
  assert.equal(backTo(undefined, false, false, 'air'), 'none', 'none kept, none brought');
});

test("back from a result to the globe's step brings everywhere's results, on the same page too", () => {
  assert.equal(backTo(everywhere, true, true, ''), 'all', 'the result opened over the page: its words gone, brought back');
});

test("back right after the globe closes everywhere's results onto the page's, the words kept", () => {
  assert.equal(backTo(own, true, false, 'air'), 'scope', "the step under the globe's: the page's own again");
  assert.equal(backTo(own, true, false, 'air '.trim()), 'scope');
});

test("a step over this same page never brings back a search the words left (the full player's, 0.16.0)", () => {
  assert.equal(backTo(own, true, false, ''), 'none');
  assert.equal(backTo(own, true, false, 'other'), 'none');
});

test("the globe is a step while the search has words, and its back is the scope's", () => {
  const search = read('globalSearch.svelte.ts');
  const at = search.indexOf('export function chooseScope(');
  assert.ok(at > 0, 'globalSearch gives chooseScope');
  const fn = search.slice(at, search.indexOf('\n}\n', at));
  assert.ok(fn.includes('history.pushState(') && fn.includes('globe: true'), "a step, marked as the globe's");
  assert.ok(fn.includes('history.back()'), "off on its own step: back, not a second step");
  const pop = search.slice(search.indexOf("addEventListener('popstate', () => {\n    const kept"));
  assert.ok(pop.includes("=== 'scope'"), "back's scope alone is taken");
  assert.ok(read('ContentControls.svelte').includes("onclick={() => chooseScope(globeOn ? 'page' : 'everywhere')}"), 'the globe goes through it');
});
