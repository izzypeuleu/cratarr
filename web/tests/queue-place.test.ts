// Where tracks added by hand go, as one rule (decision 0033, amended): Play next right after the playing track, Add to queue
// after everything to come but Autoplay's tail. The page places by rules::add_place in rules.wasm, checked here against
// server/rules/tests/vectors/add_place.json, the cases Cratarr's queue answers to. The page keeps no copy of it. rules.wasm is
// rebuilt at batch assembly (the batching rules): until then the tests through it are red. A row's tap goes the same way
// (play_now), and a Play that replaces the queue (play_replace, SCENARIOS-PB).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

type Case = { name: string; lanes: string[]; current: number | null; by: 'next' | 'last'; expected: number };
const cases: Case[] = JSON.parse(readFileSync(new URL('../../server/rules/tests/vectors/add_place.json', import.meta.url), 'utf8'));
const { instantiateRules } = await import('../src/lib/wasm/brakeRules.ts');
const wasm = await instantiateRules(readFileSync(new URL('../src/lib/wasm/rules.wasm', import.meta.url)));
const place = (await import('../src/lib/wasm/queuePlace.ts').catch(() => ({}))) as {
  addPlaceWith?: Function;
  playNowWith?: Function;
  jumpPlaceWith?: Function;
  playReplaceWith?: Function;
  playQueuedWith?: Function;
  addedWaitingWith?: Function;
};
type PlayCase = { name: string; lanes: string[]; current: number | null; added: number; start: number; most: number; expected: { order: { from: number; lane: string }[]; at: number } };
const plays: PlayCase[] = JSON.parse(readFileSync(new URL('../../server/rules/tests/vectors/play_now.json', import.meta.url), 'utf8'));
type ReplaceCase = Omit<PlayCase, 'most'> & { keep: boolean; most: number };
const replaces: ReplaceCase[] = JSON.parse(readFileSync(new URL('../../server/rules/tests/vectors/play_replace.json', import.meta.url), 'utf8'));
type WaitingCase = { name: string; lanes: string[]; current: number | null; expected: number };
const waiting: WaitingCase[] = JSON.parse(readFileSync(new URL('../../server/rules/tests/vectors/added_waiting.json', import.meta.url), 'utf8'));
type JumpCase = { name: string; current: number | null; target: number; len: number; expected: number | null };
const jumps: JumpCase[] = JSON.parse(readFileSync(new URL('../../server/rules/tests/vectors/jump_place.json', import.meta.url), 'utf8'));
type QueuedCase = Omit<PlayCase, 'added' | 'start' | 'expected'> & { matches: number[]; expected: PlayCase['expected'] | null };
const queued: QueuedCase[] = JSON.parse(readFileSync(new URL('../../server/rules/tests/vectors/play_queued.json', import.meta.url), 'utf8'));
const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("AQ1–AQ9: a track added by hand goes where the table says", () => {
  assert.equal(typeof place.addPlaceWith, 'function', 'the page places through lib/wasm/queuePlace.ts');
  assert.ok(cases.length >= 11);
  for (const c of cases) assert.equal(place.addPlaceWith!(wasm, c.lanes, c.current, c.by), c.expected, c.name);
});

test("the page's player keeps no copy of the rule", () => {
  const p = read('lib/localPlayer.svelte.ts');
  assert.doesNotMatch(p, /how === 'next' \? 0 : addedAhead/, "Add to queue's place is the rule's, not the run added before");
  assert.match(p, /addPlace\(/, 'enqueue places by the rule');
});

test("PB.4: a row's tap arranges the queue as the table says (play_now)", () => {
  assert.equal(typeof place.playNowWith, 'function', 'the page arranges through lib/wasm/queuePlace.ts');
  assert.ok(plays.length >= 9);
  for (const c of plays) assert.deepEqual(place.playNowWith!(wasm, c.lanes, c.current, c.added, c.start, c.most), c.expected, c.name);
});

test("PB.11: a row's tap of a track already queued arranges the queue as the table says (play_queued)", () => {
  assert.equal(typeof place.playQueuedWith, 'function', 'the page arranges through lib/wasm/queuePlace.ts');
  assert.ok(queued.length >= 9);
  for (const c of queued) assert.deepEqual(place.playQueuedWith!(wasm, c.lanes, c.current, c.matches, c.most), c.expected, c.name);
});

test("HP2, PB.14: a track tapped in the queue plays where the table says; a played one, none: a new entry", () => {
  assert.equal(typeof place.jumpPlaceWith, 'function', 'the page places a jump through lib/wasm/queuePlace.ts');
  assert.ok(jumps.length >= 7);
  for (const c of jumps) assert.equal(place.jumpPlaceWith!(wasm, c.current, c.target, c.len), c.expected, c.name);
});

test('PB.1–PB.10: a Play replaces the queue as the table says, and the sheet counts what it says (SCENARIOS-PB)', () => {
  assert.equal(typeof place.playReplaceWith, 'function', 'the page replaces through lib/wasm/queuePlace.ts');
  assert.equal(typeof place.addedWaitingWith, 'function', 'and counts through it');
  assert.ok(replaces.length >= 10 && waiting.length >= 6);
  for (const c of replaces) assert.deepEqual(place.playReplaceWith!(wasm, c.lanes, c.current, c.added, c.start, c.keep, c.most), c.expected, c.name);
  for (const c of waiting) assert.equal(place.addedWaitingWith!(wasm, c.lanes, c.current), c.expected, c.name);
});
