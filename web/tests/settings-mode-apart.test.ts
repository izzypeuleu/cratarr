// Basic or Advanced kept apart for Settings' page and its panel (0.19.1, the owner, 2026-12-08), as their search and filter are:
// each this device's, kept as its layout is; never the account's (an account's would need reconciling across devices).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

(globalThis as Record<string, unknown>).$state = <T>(v: T) => v;
(globalThis as Record<string, unknown>).$effect = Object.assign(() => {}, { root: () => () => {} });
const basic = (await import('../src/lib/settings/basic.svelte.ts')) as Record<string, (...a: unknown[]) => unknown>;
const { prefs } = await import('../src/lib/prefs.svelte.ts');

const source = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("changing the panel's mode leaves the page's as it was, and back", () => {
  basic.chooseMode('page', 'advanced');
  basic.chooseMode('panel', 'basic');
  assert.equal(basic.modeChosen('page'), 'advanced', "the page's stays Advanced");
  assert.equal(basic.modeChosen('panel'), 'basic');
  basic.chooseMode('page', 'basic');
  basic.chooseMode('panel', 'advanced');
  assert.equal(basic.modeChosen('panel'), 'advanced', "the panel's stays Advanced");
  assert.equal(basic.modeChosen('page'), 'basic');
  assert.equal(basic.settingsBasic('page'), true);
  assert.equal(basic.settingsBasic('panel'), false);
});

test('none held is Advanced, each on its own', () => {
  prefs.settingsAdvanced = null;
  (prefs as Record<string, unknown>).settingsAdvancedPanel = null;
  assert.equal(basic.modeChosen('page'), 'advanced');
  assert.equal(basic.modeChosen('panel'), 'advanced');
});

test("neither is sent to the account; each is kept on this device; the panel reads its own", () => {
  const account = source('lib/accountPrefs.svelte.ts');
  assert.ok(!account.includes('settings_advanced'), 'no account preference');
  const kept = source('lib/prefs.svelte.ts');
  const personal = kept.match(/const PERSONAL = \[([^\]]*)\]/)![1];
  assert.ok(!personal.includes('settingsAdvanced'), "neither is the account's own");
  assert.ok(kept.includes("const CHOICES = ['settingsAdvanced', 'settingsAdvancedPanel'] as const;"), 'each read back on this device');
  const panel = source('lib/SettingsPanel.svelte');
  assert.ok(!/settingsBasic\(\)|modeChosen\(\)/.test(panel), 'the panel names its mode');
  assert.ok(panel.includes("settingsBasic('panel')"));
  assert.ok(source('Settings.svelte').includes("settingsBasic('page')"));
});
