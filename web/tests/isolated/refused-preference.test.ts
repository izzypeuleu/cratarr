// LI10 (3) (SCENARIOS-LB.md LI10, page `a_refused_preference_takes_the_accounts_value`): the tablet's page holds its libraries switched
// off in 0.17's path keys. Its compare takes the account's converted value (later); then, before that has answered, alice turns
// Archive off in a path key. The server refuses the value (an unknown key the PUT adds, LI9), and the page then shows the account's
// value, so Archive reads on again and she sees it. Turning Archive off again, now in id keys, is kept. Never: a device sending a
// refused value again at every compare. Red first: the page swallowed a refusal (lib/accountPrefs' send, "not reached").
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setTimeout as wait } from 'node:timers/promises';
import { effects } from '../harness/pageGlobals.ts';

type Held = { value: unknown; changed: number };
const T0 = Date.now() - 60_000;
/** The account's preferences as the server keeps them after the upgrade (hers converted at t0), and each value sent. */
const held: Record<string, Held> = { hidden_libraries: { value: ['cratarr/1'], changed: T0 } };
const sent: unknown[] = [];
/** A key of 0.17's: a library by its path (`cratarr//media/Archive`), which no library is now. */
const pathKey = (k: string) => k.startsWith('cratarr/') && !/^cratarr\/\d+$/.test(k);
const json = (status: number, v: unknown) => new Response(JSON.stringify(v), { status, headers: { 'content-type': 'application/json' } });
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  const path = String(input);
  const key = path.match(/\/api\/me\/preferences\/(\w+)$/)?.[1];
  if (key && init?.method === 'PUT') {
    const { value, changed } = JSON.parse(String(init.body));
    sent.push(value);
    const unknown = (value as string[]).find(pathKey);
    if (key === 'hidden_libraries' && unknown) return json(400, { error: `No library ${unknown}` });
    if (!held[key] || changed > held[key].changed) held[key] = { value, changed };
    return json(200, held[key]);
  }
  return json(200, path.endsWith('/api/me/preferences') ? { values: held } : {});
}) as typeof fetch;

const { accountLearnt } = await import('../../src/lib/account.ts');
const { prefs } = await import('../../src/lib/prefs.svelte.ts');
const { emit } = await import('../../src/lib/events.svelte.ts');
const mine = effects.length;
await import('../../src/lib/accountPrefs.svelte.ts');

/** What the page's reactions would do now: this device's changes noted, and sent once their wait is over. */
async function settled() {
  for (const run of effects.slice(mine)) run();
  await wait(650);
}

test("a refused preference takes the account's value: Archive reads on again, and the refused value is never sent again", async () => {
  // The tablet's copy, from 0.17: Incoming and a Jellyfin library off, in path keys, changed a day before the upgrade.
  prefs.hiddenLibraries = ['cratarr//media/Incoming', 'jf/9f1c'];
  accountLearnt('alice');
  await settled();
  assert.deepEqual(prefs.hiddenLibraries, ['cratarr/1'], "(1) the compare takes the account's converted value");
  sent.length = 0;

  // (3) Archive turned off in a path key: sent, refused.
  prefs.hiddenLibraries = ['cratarr/1', 'cratarr//media/Archive'];
  await settled();
  assert.deepEqual(sent, [['cratarr/1', 'cratarr//media/Archive']], 'sent once');
  await settled();
  assert.deepEqual(prefs.hiddenLibraries, ['cratarr/1'], "the account's value shows: Archive reads on again");

  // Compared again (another device's change, the channel back): the refused value is not sent again.
  emit('changed', { area: 'preferences' });
  await settled();
  emit('changed', { area: 'preferences' });
  await settled();
  assert.deepEqual(sent, [['cratarr/1', 'cratarr//media/Archive']], 'never sent again at a compare');

  // Turned off again, now in id keys: kept.
  prefs.hiddenLibraries = ['cratarr/1', 'cratarr/2'];
  await settled();
  assert.deepEqual(held.hidden_libraries.value, ['cratarr/1', 'cratarr/2'], 'kept');
  assert.deepEqual(prefs.hiddenLibraries, ['cratarr/1', 'cratarr/2']);
});
