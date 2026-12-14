// Levelling as one rule (SCENARIOS-TP18): the page's player takes a track's level from rules::level in rules.wasm, checked here
// against shared/rules.json's `level` rows, the same rows the server's and the app's tests read. The page keeps no copy of it:
// no −6 dB of its own, no gain or peak read, no album-in-order test of its own; a level decided at the track's start and held
// (the owner, 2026-11-26); one shown number, 1 decimal, from the rule (LV2); a failed gain ask asked again at the track's next
// start, never kept (LV5). rules.wasm is rebuilt at batch assembly (the batching rules): until then the first two tests are red.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const rules = JSON.parse(readFileSync(new URL('../../shared/rules.json', import.meta.url), 'utf8'));
const { instantiateRules } = await import('../src/lib/wasm/brakeRules.ts');
const wasm = await instantiateRules(readFileSync(new URL('../src/lib/wasm/rules.wasm', import.meta.url)));
const { levelWith, albumWiseWith } = await import('../src/lib/wasm/level.ts');
const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("L1–L11: a track's level is the table's", () => {
  for (const c of rules.level.level) {
    const l = levelWith(wasm as never, { trackDown: c.track, albumDown: c.album }, c.album_wise, c.unknown === 'typical');
    assert.ok(Math.abs(l.factor - c.factor) < 1e-9, `${c.row}: factor ${l.factor} vs ${c.factor}`);
    assert.equal(l.shownDb, c.shown_db, `${c.row}: shown dB`);
    assert.equal(l.known, c.known, `${c.row}: known`);
  }
  // A failed or empty answer ({}) is row L9's: nothing known.
  const failed = levelWith(wasm as never, {}, true, true);
  assert.equal(failed.known, false);
  assert.equal(failed.shownDb, rules.level.unknown_db);
});

test('A1–A6: an album in its own order is the table\'s', () => {
  for (const c of rules.level.album_wise) {
    const of = (n: { album: string | null; lane: boolean } | null) => !!n && !n.lane && !!c.album && n.album === c.album;
    assert.equal(albumWiseWith(wasm as never, !!c.album, of(c.prev), of(c.next), c.shuffled), c.in_order, c.row);
  }
});

test("the page's player keeps no copy of the rule", () => {
  const p = read('lib/localPlayer.svelte.ts');
  assert.doesNotMatch(p, /UNKNOWN_DB/, 'no −6 dB of its own');
  assert.doesNotMatch(p, /\b(trackGain|albumGain|trackPeak|albumPeak)\b/, 'no gain or peak read: the old-server fallback goes (LV6)');
  assert.doesNotMatch(p, /const sameAlbum/, 'no album-in-order test of its own');
  assert.match(p, /levelWith\(/, "its level from the rule");
  assert.match(p, /albumWiseWith\(/, "its album's order from the rule");
  assert.match(p, /local\.levelDb = /, 'the shown dB is still told');
  assert.doesNotMatch(p, /Math\.round\(20 \* Math\.log10/, 'the shown dB is the rule\'s, not worked out from the factor (LV2)');
});

test('LV5: a failed gain ask is asked again at the track\'s next start, never kept', () => {
  const p = read('lib/localPlayer.svelte.ts');
  assert.match(p, /async function appendTrack[\s\S]*?wantGain\(index, true\);/, "a track's start asks again past a failure");
  assert.match(p, /failedGains\.add\(key\)/, 'a failure is marked, so a start can ask again');
  assert.doesNotMatch(p, /\(\) => gains\.set\(key, \{\}\)\)/, 'not kept as an answer for good');
});
