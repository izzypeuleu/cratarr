// A sidebar section (Library, Discover) kept open through a pick and a page change (lib/prefs sidebarStaysOpen, App):
// the default is off and a saved value reads back, Reset puts it back, and the triggers in App follow it — with it on,
// a pick, the pointer leaving and a page change leave the section open; a click elsewhere on the page still folds it;
// folded, a kept section shows as closed. The page takes a whole app, so its wiring is read the way tests/layout-wide
// does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';

const source = (f: string) => readFileSync(new URL(`../../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const { DEFAULTS, fromSaved, prefs, resetPrefs } = await import('../../src/lib/prefs.svelte.ts');

test('off by default, and a saved true or a saved false reads back as it is', () => {
  assert.equal(DEFAULTS.sidebarStaysOpen, false);
  assert.equal(fromSaved('sidebarStaysOpen', true), true);
  assert.equal(fromSaved('sidebarStaysOpen', false), false);
  assert.equal(fromSaved('sidebarStaysOpen', 'yes'), false, 'not a yes or no: its default');
});

test('Reset puts it back to off', () => {
  prefs.sidebarStaysOpen = true;
  resetPrefs();
  assert.equal(prefs.sidebarStaysOpen, false);
});

test('a pick keeps the section open with the preference on, folds it when off, and folded all the same', () => {
  const app = source('App.svelte');
  assert.ok(app.includes('function subPicked(s: Sub) {'));
  const pick = app.slice(app.indexOf('function subPicked'), app.indexOf('}', app.indexOf('function subPicked')));
  assert.ok(pick.includes('if (!prefs.sidebarStaysOpen || prefs.navFolded) opened = null;'), 'off, or the sidebar folded: the section goes');
  assert.ok(pick.includes('peek = false;'), 'the peeked sidebar goes back onto its strip');
  assert.ok(app.includes('onclick={() => subPicked(s)}'), 'the sub-link picks through it');
});

test('with the preference on, the pointer leaving keeps the section; a click elsewhere on the page still folds it', () => {
  const app = source('App.svelte');
  const leave = app.slice(app.indexOf('function pointerLeft'), app.indexOf('}', app.indexOf('function pointerLeft')));
  assert.ok(leave.includes('peek = false;'), 'back onto the strip, folded or not');
  assert.ok(leave.includes('if (!prefs.sidebarStaysOpen || prefs.navFolded) opened = null;'), 'only the section fold follows the switch, and folded it goes as a pick does');
  assert.ok(app.includes('onpointerleave={(e) => e.pointerType === \'mouse\' && navDrag === null && pointerLeft()}'));
  // The click outside the section is not gated: a decision made elsewhere on the page folds it whatever the switch says.
  const away = app.slice(app.indexOf('const away = (e: MouseEvent) =>'), app.indexOf("removeEventListener('click', away, true)"));
  assert.ok(away.includes("if (!(e.target as Element | null)?.closest?.(`[data-section=\"${opened}\"]`)) opened = null;"));
});

test('folded, a section kept by the preference shows as closed, not expanded', () => {
  const app = source('App.svelte');
  assert.ok(app.includes('const openSection = $derived(opened && (peek || !navFoldedNow) ? opened : null);'), 'what shows as open');
  assert.ok(!app.includes('aria-expanded={opened === p.id}'), "a section's name says what shows, not what is kept");
});

test('the switch applies only beside the sidebar, where the pages are; the rows of the bar above it are the other way round', () => {
  const part = source('lib/settings/LayoutPart.svelte');
  const row = part.slice(part.indexOf('name="Keep the sidebar section open"'), part.indexOf('/>', part.indexOf('name="Keep the sidebar section open"')));
  assert.ok(row.includes('disabled={!side}'), 'dimmed where there is no sidebar: a narrow window, the pages in the bar');
  assert.ok(row.includes('more={side ? null : NARROW}'), 'its (i) says why where it does not apply');
  assert.ok(row.includes("line={side ? 'Library, Discover' : 'Only on a wide window'}"));
  assert.ok(row.includes('toggle={{ checked: prefs.sidebarStaysOpen && side, onchange:'), 'the switch shows the value only where it applies');
  // Reset offers it where the page shows it: after the Mini player, not before.
  const reset = part.slice(part.indexOf("offerReset('layout'"), part.indexOf(']);'));
  assert.ok(reset.indexOf("pref('miniAt'") < reset.indexOf("pref('sidebarStaysOpen'"), 'in the order of the rows');
});

test('a page change follows the switch; focus leaving folds whatever the switch says', () => {
  const app = source('App.svelte');
  // A page change folds every section, unless the person chose that they stay open.
  const from = app.indexOf('// Gone to (one of its links');
  const change = app.slice(from, app.indexOf('});', from));
  assert.ok(change.includes('if (!prefs.sidebarStaysOpen) opened = null;'), 'a page change follows the switch, folding the section when it is off');
  assert.ok(!change.includes('prefs.navFolded'), 'folded or not, the page change is the switch\'s to follow');
  // Focus leaving a section is a decision made away from it: it folds whatever the switch says.
  const left = app.indexOf('function sectionLeft');
  const leave = app.slice(left, app.indexOf('}', left));
  assert.ok(leave.includes('if (opened === id &&') && leave.includes('opened = null;'), 'a section left behind folds, and says so by clearing it');
  assert.ok(!leave.includes('prefs.sidebarStaysOpen'), "focus leaving is not the switch's to follow");
});
