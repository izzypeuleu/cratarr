// Previous and Next on the mini player (0.19.6; the owner, 2026-12-14: "extremely relevant for tablets and more so even for
// desktops"): two rows in Settings › Layout, kept on the device, one for each, each its button switched on or off, off until
// turned on (the bar as it was). They sit all the way at the mini player's right end, Previous before Next, and send what its
// swipe sends; the swipe stays. Their keeping on the real lib/prefs; the rows, Reset and the bar read from their sources (a
// whole app to draw them). Red first.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';

const { DEFAULTS, fromSaved } = await import('../../src/lib/prefs.svelte.ts');
const source = (file: string) => readFileSync(new URL(`../../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const keys = DEFAULTS as unknown as Record<string, unknown>;
const saved = fromSaved as (key: string, value: unknown) => unknown;

test('each is kept on the device, off until turned on', () => {
  assert.equal(keys.miniPrevious, false, 'Previous off by default');
  assert.equal(keys.miniNext, false, 'Next off by default');
  assert.equal(saved('miniPrevious', true), true, 'kept on');
  assert.equal(saved('miniNext', true), true, 'kept on');
  assert.equal(saved('miniNext', 'on'), false, 'what is not a yes or no: off');
  const personal = source('prefs.svelte.ts').match(/const PERSONAL = \[([^\]]*)\]/)?.[1] ?? '';
  assert.ok(personal.length > 0, "the account's own are listed");
  assert.doesNotMatch(personal, /mini(Previous|Next)/, "the device's, never the account's");
});

test('Settings › Layout has a row for each, and its Reset puts both back', () => {
  const layout = source('settings/LayoutPart.svelte');
  for (const [key, name] of [['miniPrevious', 'Previous button'], ['miniNext', 'Next button']]) {
    const row = layout.match(new RegExp(`<Item\\s+name="${name}"[\\s\\S]*?/>`))?.[0] ?? '';
    assert.ok(row, `a row "${name}"`);
    assert.match(row, new RegExp(`toggle=\\{\\{ checked: prefs\\.${key}, onchange: \\(on\\) => \\(prefs\\.${key} = on\\) \\}\\}`), `${name}: switched on or off`);
    assert.match(layout, new RegExp(`pref\\('${key}', '${name}'\\)`), `${name}: put back by Reset`);
  }
  assert.ok(layout.indexOf('name="Previous button"') > layout.indexOf('name="Mini player"'), "after the mini player's edge");
  assert.ok(layout.indexOf('name="Next button"') > layout.indexOf('name="Previous button"'), 'Previous before Next');
});

test('on the bar they sit at its right end, Previous before Next, each when switched on, sending what the swipe sends', () => {
  const mini = source('MiniPlayer.svelte');
  const idle = mini.indexOf('<!-- Nothing playing');
  assert.ok(idle > 0, "the bar's idle state");
  const previous = mini.match(/\{#if prefs\.miniPrevious\}\s*<button class="own skip"[^>]*aria-label="Previous"[^>]*onclick=\{\(\) => send\('previous'\)\}[^>]*>\s*<Icon name="previous"/);
  const next = mini.match(/\{#if prefs\.miniNext\}\s*<button class="own skip"[^>]*aria-label="Next"[^>]*onclick=\{\(\) => send\('next'\)\}[^>]*>\s*<Icon name="next"/);
  assert.ok(previous, 'Previous: shown when switched on, it sends previous; its own (the swipe leaves it alone)');
  assert.ok(next, 'Next: shown when switched on, it sends next');
  const at = (text: string) => mini.indexOf(text);
  const order = [at('class="own queue"'), at('class="own device"'), mini.lastIndexOf('class="own fav"'), previous.index!, next.index!];
  assert.deepEqual([...order].sort((a, b) => a - b), order, 'the queue, the device, the heart, then Previous and Next');
  assert.ok(next.index! < idle, 'on the bar of what plays');
  assert.match(mini, /send\(mx < 0 \? 'next' : 'previous'\)/, 'the swipe stays');
  assert.match(source('MiniPlayer.svelte').match(/<style>([\s\S]*)<\/style>/)?.[1] ?? '', /\.skip\b/, 'drawn as the bar\'s other buttons');
});
