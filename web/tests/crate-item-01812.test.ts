// 0.18.12, the owner's crate item (trunk plans.md "For a point release"), as the page's sources say it: an edited crate saves again
// (its rev with the save, the head's change too); the builder shows from every start (a draft's libraries left out required by
// type); Delete asks first, as a playlist's does; a view's error never kills the panel. Their behaviour: tests/isolated
// crate-own-writes and crate-deleted-panel, and the browser's crates.e2e.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('part 1: an edited crate saves with the rev its editor read; the head’s change keeps it, and its libraries, in the draft', () => {
  const api = read('lib/api.ts');
  assert.match(api, /export const updateCrate = \([^)]*rev: number \| undefined\)/, 'the save takes the rev');
  assert.match(api, /JSON\.stringify\(\{ name, conditions, off, rev \}\)/, 'and says it');
  const head = read('lib/CrateHead.svelte');
  assert.match(head, /keepDraft\(crate, \{[^}]*\boff\b[^}]*\brev\b[^}]*\}\)/, "the head's change: its draft keeps the rev and its libraries");
  const view = read('lib/PlaylistView.svelte');
  assert.match(view, /resumable\(b\.id, keptDraft\(b\.id\)\)/, 'a kept draft without its rev is not gone on with');
  assert.match(view, /crateDraft = draftOf\(c\)/, "the crate's answer, rev and all, is the draft");
});

test("part 2: a draft's libraries left out are required by type, so the editor's bind:off is never undefined", () => {
  assert.match(read('lib/crates.svelte.ts'), /export type CrateDraft = \{[^]*?\n  off: string\[\];\n[^]*?\n  rev\?: number;\n\};/);
});

test('part 3: Delete asks first, from the menu and from the edit bar, and closes every view of the crate', () => {
  const menu = read('lib/CrateMenu.svelte');
  assert.doesNotMatch(menu, /onclick=\{\(\) => run\(\(\) => deleteOwnCrate\(id\)/, 'the menu no longer deletes at once');
  assert.match(menu, /<ConfirmSheet[^>]*title=\{`Delete \$\{name\}\?`\}[^]*?deleteOwnCrate\(id\)/, 'it asks, then deletes');
  const view = read('lib/PlaylistView.svelte');
  assert.doesNotMatch(view, /crateDeleteArmed/, 'the edit bar’s trash no longer arms');
  assert.match(view, /<ConfirmSheet[^>]*title=\{`Delete \$\{title\}\?`\}[^]*?deleteOwnCrate\(/, 'it asks too');
  assert.match(read('lib/crates.svelte.ts'), /export async function deleteOwnCrate[^]*?crateDeleted\(id\)/, 'every view of it closed');
});

test("part 4: each panel view in an error boundary that shows the error and logs it", () => {
  const boundary = read('lib/PanelBoundary.svelte');
  assert.match(boundary, /<svelte:boundary onerror=\{[^}]*\}>/);
  assert.match(boundary, /\{#snippet failed\(/, 'the error shown');
  assert.match(boundary, /note\('warn', [^)]*'page'\)/, "logged, on the page's log");
  const app = read('App.svelte');
  // Inside each of the panel's two Holds (beside the page, and the narrow screen's layer), around every view they hold.
  assert.equal((app.match(/letGoHeld\(\)\)?\}><PanelBoundary key=\{panel\.viewed\}>/g) ?? []).length, 2, 'both panel places, every view');
  assert.equal((app.match(/<\/PanelBoundary><\/Hold>/g) ?? []).length, 2);
});
