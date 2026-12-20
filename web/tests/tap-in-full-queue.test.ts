// A row's tap in a full queue plays the tapped track (0.19.9 fix 16). At 500 tracks (the queue's most), the rules make room
// for the tapped one by letting the oldest played go, so every place after it moves up one: the tapped track's place became
// the playing one's old place. The stream's parts know a track only by its place, so the jump found the playing track's part
// there and played it from its start, while the page showed and reported the tapped track (production, 2026-12-20: every
// tap on a record's rows played its track 2 again). Where the queue's places move, the stream starts afresh at the tapped
// track; where they stay (under 500), it goes on gaplessly as before.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { instantiateRules } = await import('../src/lib/wasm/brakeRules.ts');
const wasm = await instantiateRules(readFileSync(new URL('../src/lib/wasm/rules.wasm', import.meta.url)));
const { playNowWith, playQueuedWith } = await import('../src/lib/wasm/queuePlace.ts');
const { placesMoved } = await import('../src/lib/player/placesMoved.ts');

const own = (n: number) => Array.from({ length: n }, () => 'own');
const MOST = 500;

test('a tap in a queue of exactly 500: the oldest played goes, the places move by one', () => {
  const made = playNowWith(wasm, own(500), 10, 1, 0, MOST);
  assert.equal(made.order.length, 500);
  assert.equal(made.at, 10, "the tapped track at the playing one's old place");
  assert.equal(placesMoved(made.order, 10), 1);
});

test('a tap in a queue past 500: several go, the places move by as many', () => {
  const made = playNowWith(wasm, own(503), 10, 1, 0, MOST);
  assert.equal(made.order.length, 500);
  assert.equal(placesMoved(made.order, 10), 4);
});

test('a tap on a played track in a full queue (it plays again as a new entry): the places move too', () => {
  const made = playQueuedWith(wasm, own(500), 10, [3], MOST);
  assert.ok(made);
  assert.equal(placesMoved(made.order, 10), 1);
});

test('under 500, or a track still to come: no place moves, the stream goes on as it was', () => {
  assert.equal(placesMoved(playNowWith(wasm, own(384), 10, 1, 0, MOST).order, 10), 0);
  assert.equal(placesMoved(playQueuedWith(wasm, own(500), 10, [20], MOST)!.order, 10), 0);
  assert.equal(placesMoved([], -1), 0, 'nothing playing');
});

test("the page's player starts the stream afresh where the places moved", () => {
  const player = readFileSync(new URL('../src/lib/localPlayer.svelte.ts', import.meta.url), 'utf8');
  const made = player.slice(player.indexOf('function playMade('), player.indexOf('function playMade(') + 2500);
  assert.match(made, /placesMoved\(made\.order, local\.index\)/);
  assert.match(made, /if \(moved\) return void skipRamped\(\(\) => fresh\(at, 0, true\)\);/);
});
