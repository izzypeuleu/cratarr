// SD3: no approval words (SCENARIOS-DC2 SD3, SB1; lane E run 1 removed `/api/requests/decide`). The page's half: the fallbacks to
// "Approved" go (lib/requestState.ts, its `standing` where the server's state says nothing more than wanted), the Queue list goes
// (lib/requestLists.ts), RequestsPanel says no approval word, and the dead post (`decideRequests`) and its one use go. A source scan
// of the files named, as the scenario's `no_approval_words_remain` is (Discover's own "Approved" is page run 9's file: it waits).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const { standing, cardStanding } = await import('../src/lib/requestState.ts');
const { REQUESTS_LISTS } = await import('../src/lib/requestLists.ts');

test('SD3: a request wanted with nothing more said reads the server\'s own words, never "Approved"', () => {
  const said = (t: number) => `at ${t}`;
  const wanted = { status: 'approved', at: 5, state: { state: 'wanted' } as never };
  assert.equal(standing(wanted, said), 'On its way');
  assert.equal(standing({ status: 'approved', at: 5 }, said), 'On its way', 'a request just made, no state yet');
  assert.equal(cardStanding(wanted, said), 'On its way');
  for (const f of ['lib/requestState.ts', 'lib/requestLists.ts', 'lib/RequestsPanel.svelte', 'lib/requests.svelte.ts'])
    assert.doesNotMatch(read(f), /'Approved'|"Approved"|>Approved|Approve\b|approve come here|Approved requests/, `${f}: an approval word`);
});

test('SD3: Requests has no Queue', () => {
  assert.deepEqual(REQUESTS_LISTS.map((l) => l.id), ['mine', 'lidarr', 'soulseek']);
  assert.ok(!REQUESTS_LISTS.some((l) => l.label === 'Queue' || l.name === 'Queue'));
  assert.doesNotMatch(read('App.svelte'), /'waiting' : 'mine'/, 'Requests opens on one\'s own');
});

test('SD3: the dead post to /api/requests/decide goes, and its use', () => {
  assert.doesNotMatch(read('lib/api.ts'), /decideRequests|\/api\/requests\/decide/);
  assert.doesNotMatch(read('lib/requests.svelte.ts'), /decideRequests|export async function decide\(/);
});
