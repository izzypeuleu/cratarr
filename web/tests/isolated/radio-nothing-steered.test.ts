import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, settle, track } from '../harness/fakeStream.ts';

// SCENARIOS-RD1 RD1.4: a player steered by Play On (or the app under its own page) reports an empty Radio or Autoplay answer
// as `notice: {what, why, track}`; the page says it once, in the same words as its own (RD1.2), from the report: no log line
// (the player that asked logged it, RD1.3) and no ask of its own. Red first: the field is dropped.
const { local } = player;
const { toast } = await import('../../src/lib/toast.svelte.ts');
const { logLines } = await import('../../src/lib/deviceLog.ts');
let asks = 0;
let logPosts = 0;
const realFetch = globalThis.fetch;
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  if (String(input).includes('/api/radio/next')) asks++;
  if (String(input).includes('/api/log/page')) logPosts++;
  return realFetch(input, init);
}) as typeof fetch;

const queue = ['a', 'b'].map((id) => track(id, 100));
const report = (notice?: unknown) =>
  player.reportedBy({ queue, index: 0, positionMs: 1000, durationMs: 100_000, paused: false, radio: true, ...(notice === undefined ? {} : { notice }) });
const playbackLines = () => logLines.filter((l) => l.area === 'playback' && /found nothing/.test(l.what));

beforeEach(async () => {
  await fromRest();
  player.drive('Phone');
  asks = 0;
  logLines.length = 0;
  toast.dismiss();
});

test("a_steered_players_empty_radio_is_said_on_the_page", async () => {
  report();
  await settle();
  assert.equal(toast.current, null, 'nothing said before the notice');
  report({ what: 'radio', why: 'all_queued', track: 'a' });
  await settle();
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Radio found nothing like this track', 'warn']);
  // The same notice in the next reports, while it stands: said once.
  toast.dismiss();
  report({ what: 'radio', why: 'all_queued', track: 'a' });
  report({ what: 'radio', why: 'all_queued', track: 'a' });
  await settle();
  assert.equal(toast.current, null, 'said once');
  assert.equal(playbackLines().length, 0, "the player's own line, not the page's");
  assert.equal(asks, 0, 'the page asks nothing for a player it steers');
  assert.equal(local.queue.length, 2);
});

test("a steered player's Autoplay notice in its words; a notice gone and back is said again", async () => {
  report({ what: 'autoplay', why: 'none_alike', track: 'a' });
  await settle();
  assert.equal(toast.current?.text, 'Autoplay found nothing more like this');
  toast.dismiss();
  report();
  report({ what: 'autoplay', why: 'none_alike', track: 'a' });
  await settle();
  assert.equal(toast.current?.text, 'Autoplay found nothing more like this', 'a new notice after one without');
});

test('a notice of another shape is not said', async () => {
  for (const notice of [null, 'radio', { what: 'shuffle', why: 'x', track: 'a' }, { what: 'radio', track: 'a' }]) report(notice);
  await settle();
  assert.equal(toast.current, null);
});

test("a player with no rules library says in red that Radio can't choose offline, once", async () => {
  report({ what: 'radio', why: 'no_rules', track: 'a' });
  await settle();
  assert.deepEqual([toast.current?.text, toast.current?.tone], ["Radio can't choose offline on this device", 'error']);
  toast.dismiss();
  report({ what: 'radio', why: 'no_rules', track: 'a' });
  await settle();
  assert.equal(toast.current, null, 'said once while it stands');
  assert.equal(asks, 0);
  assert.equal(logPosts, 0, "the player logged it: the page doesn't again (RD1.4's Never)");
});

test("a player's empty answer with no reason known still says the usual words", async () => {
  report({ what: 'radio', why: 'unknown', track: 'a' });
  await settle();
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Radio found nothing like this track', 'warn']);
});
