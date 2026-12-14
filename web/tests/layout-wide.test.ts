// Layout on a window 1024 px or wider (0.19.1, the owner, 2026-12-08): only the navigation bar's own rows (its edge, hiding on an
// item, hiding while scrolling) are dimmed there; Mini player, Navigation controls and Content controls apply beside the sidebar,
// and App honours them there. The page takes a whole app, so it is read.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('on a wide window, Mini player Top puts the mini player at the top', () => {
  const app = source('App.svelte');
  assert.ok(app.includes("const miniTop = $derived(prefs.miniAt === 'top');"), 'not only on a narrow window');
  assert.ok(app.includes('class:at-top={miniTop}'));
  // Beside the sidebar: the dock's left edge is the page's (the wide layout's own rule).
  assert.match(app, /\.mini-dock,\n    \.page-row \{\n      left: calc\(var\(--nav-w\) \+ var\(--gutter-x\)\);/);
});

test("on a wide window, the controls' edges apply beside the sidebar", () => {
  const app = source('App.svelte');
  assert.ok(app.includes("const leadBottom = $derived(prefs.navControlsAt === 'bottom');"));
  assert.ok(app.includes("const rightBottom = $derived(prefs.contentControlsAt === 'bottom');"));
  assert.ok(app.includes("root.setProperty('--glass-top', leadBottom && rightBottom ? '0px' : 'var(--glass-room)');"));
  // The navigation bar's own edge stays a narrow window's.
  assert.ok(app.includes("const navBottom = $derived(phone && prefs.navAt === 'bottom');"));
});

test("Layout dims only the navigation bar's rows on a wide window, and says so only on them", () => {
  const part = source('lib/settings/LayoutPart.svelte');
  const row = (name: string) => part.slice(part.indexOf(`name="${name}"`), part.indexOf('/>', part.indexOf(`name="${name}"`)));
  for (const name of ['Navigation bar', 'Hide when opening a library item', 'Hide when scrolling']) {
    assert.ok(/disabled=\{side/.test(row(name)), `${name}: dimmed beside the sidebar`);
    assert.ok(row(name).includes('more={why}'), name);
  }
  for (const name of ['Mini player', 'Navigation controls', 'Content controls']) {
    assert.ok(!row(name).includes('disabled='), `${name}: applies at any width`);
    assert.ok(!row(name).includes('more={why}'), `${name}: no "only a narrower window"`);
  }
});
