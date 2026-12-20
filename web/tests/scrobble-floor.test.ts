// A cut play scrobbles past the floor (0.19.9; the owner: "Count, scrobble past floor"). A play a tap cut short still counts in
// Cratarr's history, but is scrobbled from this device (decision 0091) only as Last.fm and ListenBrainz have it: the track over
// 30 s and heard half its length or 4 min, whichever comes first; a length not known needs 30 s heard. One rule, Cratarr's own
// (rules::scrobble::scrobbles, the server's too), from rules.wasm: the page keeps no copy, and its cases are the server's.
// Until the module is ready a play waits for it, never sent unfloored.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { instantiateRules } = await import('../src/lib/wasm/brakeRules.ts');
const wasm = await instantiateRules(readFileSync(new URL('../src/lib/wasm/rules.wasm', import.meta.url)));
const { scrobblesWith } = await import('../src/lib/wasm/scrobbleRule.ts');

type Case = { name: string; heard_ms: number; length_ms: number; expected: boolean };
const cases: Case[] = JSON.parse(readFileSync(new URL('../../server/rules/tests/vectors/scrobbles.json', import.meta.url), 'utf8'));
const secs = (ms: number) => (ms < 0 ? null : ms / 1000);

test("every case of the server's rule answers alike here (seconds in, null where not known)", () => {
  assert.ok(cases.length >= 10, `${cases.length} cases`);
  for (const c of cases) assert.equal(scrobblesWith(wasm as never, secs(c.heard_ms), secs(c.length_ms)), c.expected, c.name);
});

test("a play waits for the rule, then is scrobbled only past the floor: the page's own answer, not a copy", async () => {
  const { scrobblesOnce } = await import('../src/lib/wasm/scrobbleRule.ts');
  assert.equal(await scrobblesOnce(5, 200), false, '5 s of 200: under the floor');
  assert.equal(await scrobblesOnce(100, 200), true, 'half of it');
  assert.equal(await scrobblesOnce(240, 900), true, '4 min of a long one');
});
