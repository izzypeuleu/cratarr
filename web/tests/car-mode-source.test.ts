// Car mode's wiring, read from the sources (this tree has no component harness: a .svelte file is protected by what it
// says, as tests/player-name.test.ts reads the page): the row in Settings › This device › Playing, the tier that row has
// under the name it shows, the player's one branch on the preference with the three actions that layout keeps, and the
// wake lock that branch holds. Each of them, so a later edit cannot quietly drop one - and the row's name, so a rename in
// one file alone fails here rather than leaving a Basic row with no tier.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { rowTier } = await import('../src/lib/settings/tiers.ts');

const source = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

/** Settings › This device's Playing group, as the part writes it. */
function playing(): string {
  const part = source('settings/DevicePart.svelte');
  const at = part.indexOf('<Group title="Playing">');
  assert.ok(at >= 0, 'This device has a Playing group');
  const end = part.indexOf('</Group>', at);
  assert.ok(end > at, 'the group closes');
  return part.slice(at, end);
}

/** The row of that group switched by prefs.carMode, as it is written. */
function carRow(): string {
  const row = [...playing().matchAll(/<Item\b[\s\S]*?\/>/g)].map((m) => m[0]).find((r) => /prefs\.carMode/.test(r));
  assert.ok(row, 'a row of Playing switched by prefs.carMode');
  return row!;
}

test("the Playing group holds a row named Car mode, whose switch reads and writes this browser's preference", () => {
  const row = carRow();
  assert.match(row, /\bname="Car mode"/, 'the row is called Car mode');
  assert.match(row, /toggle=\{\{ checked: prefs\.carMode, onchange: \(on\) => \(prefs\.carMode = on\) \}\}/, 'the switch shows it and sets it');
});

test('the tier is declared under the name the row shows, Basic, so a rename in one file alone fails here', () => {
  const name = carRow().match(/\bname="([^"]+)"/)?.[1] ?? '';
  assert.equal(name, 'Car mode');
  assert.equal(rowTier('device', name), 'basic', `"${name}" is Basic: a row switched when one gets in the car`);
});

test('the player branches on Car mode exactly once, and that branch has previous, play/pause and next', () => {
  const player = source('NowPlaying.svelte');
  const branches = [...player.matchAll(/\{#if prefs\.carMode\}/g)];
  assert.equal(branches.length, 1, 'one branch on the preference, so the layout cannot be half on');
  const from = branches[0].index!;
  const other = player.indexOf('\n    {:else}', from);
  assert.ok(other > from, 'the player it is the other of');
  const car = player.slice(from, other);
  for (const kept of ["send('previous')", 'playPause', "send('next')", 'aria-label="Previous track"', 'aria-label="Next track"'])
    assert.ok(car.includes(kept), `${kept} is in the car layout`);
  for (const frame of ['<div class="album">', '<div class="controls">', '<CoverWait', '<SeekWave', '{@render playFill()}'])
    assert.ok(car.includes(frame), `${frame} keeps the player's own composition and ramp fill in Car mode`);
  assert.match(player, /\{#snippet playFill\(\)\}[\s\S]*class="fillbg"/, "playFill carries the player's ramp fill");
  assert.match(car, /<div class="car-next">[\s\S]*Nothing comes next\./, "what comes next, in the queue's own words");
  for (const dropped of ['shuffle', 'repeat', 'sleep', 'visuals'])
    assert.ok(!car.includes(dropped), `${dropped} does not show in the car layout`);
  // The header's own classes follow the branch: the car column is not turned on its side by the landscape layout.
  const header = player.slice(player.indexOf('<header'), from);
  assert.match(header, /class:landscape=\{layout\?\.landscape && !prefs\.carMode\}/, 'landscape is not the car layout');
  assert.match(header, /class:car-now=\{prefs\.carMode\}/, 'the car header is its own');
  // And no step of the bands' layout reaches it either: a drop left over from the normal player would hide the car
  // layout's progress or shorten its title through `header.drop-progress .progress { display: none }`.
  assert.match(player, /const dropped = \(step: \(typeof STEPS\)\[number\]\) => !prefs\.carMode &&/, 'nothing is dropped in the car layout');
});

test('the car transport stops moving when the page is told to stop', () => {
  const player = source('NowPlaying.svelte');
  // Both ways this page turns motion off: the browser's own, and Settings > Display (Animations off).
  assert.match(player, /@media \(prefers-reduced-motion: reduce\) \{\s*header\.car-now \.transport button \{\s*transition: none;/, "the browser's reduced motion reaches the car transport");
  assert.match(player, /:global\(:root\[data-motion='off'\]\) header\.car-now \.transport button \{\s*transition: none;/, "the page's own Animations off reaches it too");
});

test('the player measures again when Car mode is switched either way: the key of what is shown names it', () => {
  const player = source('NowPlaying.svelte');
  const key = player.match(/const shown = \$derived\(JSON\.stringify\(\[[^\]]*\]\)\);/)?.[0] ?? '';
  assert.ok(key, 'the player keys what is shown as one value');
  assert.match(key, /prefs\.carMode/, 'the car player is another height, so its switch is part of what is laid out again');
});

test('the car layout holds the screen awake, through the function the module exports', () => {
  const player = source('NowPlaying.svelte');
  assert.match(player, /import \{ holdScreen \} from '\.\/carMode\.svelte'/, 'the player takes it from lib/carMode');
  const hold = player.indexOf('return holdScreen();');
  assert.ok(hold > 0, 'the player holds the screen');
  const effect = player.slice(player.lastIndexOf('$effect(() => {', hold), player.indexOf('});', hold) + 3);
  assert.match(effect, /if \(!prefs\.carMode\) return;/, 'only while the car layout shows');
  assert.match(effect, /return holdScreen\(\);\s*\}\);/, 'and the effect returns what lets go, as its cleanup');
  const module = source('carMode.svelte.ts');
  assert.match(module, /export function holdScreen\(\): \(\) => void \{/, 'the module exports it');
});

test("it is this browser's, not the account's: the device's blob keeps it, and nothing of the person's own", () => {
  const prefs = source('prefs.svelte.ts');
  const personal = prefs.match(/const PERSONAL = \[([^\]]*)\]/)?.[1] ?? '';
  assert.ok(personal.length > 0, "the account's own are listed");
  assert.doesNotMatch(personal, /carMode/, "the device's, so one phone in the car does not put the others there");
});
