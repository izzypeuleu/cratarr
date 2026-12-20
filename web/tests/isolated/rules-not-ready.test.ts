// A Play before rules.wasm is ready drops no track added by hand (SCENARIOS-PB PB.8's Never: "a track added by hand dropped
// without the sheet asking"). The page's Play waits for the rule to count them; where the rule never starts, they are kept
// after the tracks played, as where no sheet can show (PB.10). Imported here before anything waits for the rule, as the
// page starts: nothing between the import and the first answer lets the module's instantiation finish.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const place = await import('../../src/lib/wasm/queuePlace.ts');
// Album A playing its track 1, then Play next's p, A's track 2, Add to queue's q, Autoplay's x; album B (2 tracks) played.
const lanes = ['own', 'next', 'own', 'last', 'autoplay'];
const kept = place.replaceOrder(lanes, 0, 2, 0, true);
const cleared = place.replaceOrder(lanes, 0, 2, 0, false);
const started = (place as { queueRulesStarted?: () => boolean }).queueRulesStarted?.();

test('before the rule is ready, a Play that keeps drops none of the tracks added by hand', async () => {
  assert.deepEqual(kept.order.map((p) => p.from).toSorted((a, b) => a - b), [1, 3, 5, 6], 'p and q kept with B');
  assert.equal(kept.order[0].from, 5, "B's first track starts");
  assert.deepEqual(cleared.order.map((p) => p.from), [5, 6], 'a Clear clears');
  assert.equal(started, false, 'asked as the page starts, the rule not ready');
  await place.queueRulesReady;
  assert.deepEqual(place.replaceOrder(lanes, 0, 2, 0, true).order.map((p) => p.from), [5, 1, 6, 3], 'once ready, each in its place');
});

test("the page's Play waits for the rule before it counts what the sheet asks about", () => {
  const port = readFileSync(new URL('../../src/lib/player/port.svelte.ts', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.match(port, /if \(!queueRulesStarted\(\)\) await queueRulesReady;/);
});
