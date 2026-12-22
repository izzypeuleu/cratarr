// Car mode's preference (lib/prefs carMode): off until turned on, this browser's, and only ever a yes or a no - a saved
// value that is anything else says nothing, so a hand-edited blob or an older page cannot put the player in a car layout
// nobody asked for. Read through the module the pages read their preferences from (lib/prefs.svelte.ts: its own reader,
// not a copy of it here), on a browser's storage stood in for, with the blob an earlier page left.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const g = globalThis as Record<string, unknown>;
/** localStorage as the page finds it: a map, and the device's own blob as an earlier page left it. */
const kept = new Map<string, string>();
kept.set('cratarr-prefs', JSON.stringify({ carMode: true, theme: 'dark', levelling: false, tapeDeck: 'off' }));
g.localStorage = {
  getItem: (k: string) => kept.get(k) ?? null,
  setItem: (k: string, v: string) => void kept.set(k, v),
  removeItem: (k: string) => void kept.delete(k),
};
// Svelte's runes do nothing here: `$state` is its value, and `$effect` keeps none to run - which is what leaves the
// document out of this file (the module's own effect, which saves and applies the theme, is never called).
g.$state = <T>(v: T) => v;
g.$effect = Object.assign(() => {}, { root: () => () => {} });

const { DEFAULTS, fromSaved, prefs } = await import('../src/lib/prefs.svelte.ts');

/** Car mode as the module understands a saved value. */
const saved = (value: unknown) => fromSaved('carMode', value);

test('off on a device that has never kept it, and off with the key left out', () => {
  assert.equal(DEFAULTS.carMode, false);
  assert.equal(saved(undefined), false, 'a key that is not in the blob at all');
});

test('a saved true comes back on and a saved false stays off', () => {
  assert.equal(saved(true), true);
  assert.equal(saved(false), false);
});

test('a saved value that is not a yes or a no is ignored, and off stands', () => {
  for (const value of ['true', 'false', 'yes', 1, 0, null, {}, [], [{ carMode: true }]])
    assert.equal(saved(value), false, `${JSON.stringify(value)} was taken for a yes`);
});

test("this page's own read gives Car mode back, and leaves the fields around it as they were", () => {
  assert.equal(prefs.carMode, true, 'the device had it on');
  assert.equal(prefs.theme, 'dark', 'the theme beside it is untouched');
  assert.equal(prefs.levelling, false, 'off in the blob, and off here');
  assert.equal(prefs.tapeDeck, 'off', 'and the tape as it was left');
});
