// Ask Lidarr again (0.19.9 fix 15): a Want Lidarr didn't take (Lidarr on, the request wanted) offers it, quietly, in its sheet's
// menu, only where the server says so (`ask_lidarr_again`). It posts once; Cratarr's answer is the request as it now is and
// takes the old one's place; a refusal is said as Take back's is; no toast says it went.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { RequestStory } from '../src/lib/api.ts';

const { requestStory } = await import('../src/lib/requestStory.ts');
const { withAnswer } = await import('../src/lib/requestLists.ts');

const ROW = {
  id: 7, user: 'alice', album_key: 'quiet lanes', artist_key: 'rowan fell', release_group: null, album: 'Quiet Lanes', artist: 'Rowan Fell',
  year: 2021, cover: null, at: 1, status: 'approved', reason: null, decided_by: null, decided_at: null, fetched: null, record: 42,
  hand_over_again: false, fetches: true, line: 'Soulseek searches for it',
};
const story = (ask: boolean) =>
  ({ ...ROW, ask_lidarr_again: ask, state: { state: 'wanted' }, album_state: { state: 'looking' }, asked_at: 1 }) as unknown as RequestStory;

test('the sheet offers Ask Lidarr again only where the server says so, to its asker and an administrator', () => {
  for (const admin of [false, true]) {
    assert.ok(requestStory(story(true), admin, 2).actions.includes('askLidarr'), `admin ${admin}`);
    assert.ok(!requestStory(story(false), admin, 2).actions.includes('askLidarr'), `admin ${admin}`);
  }
});

test("Cratarr's answer takes the old request's place in every list, the others as they were", () => {
  const other = { ...ROW, id: 8 };
  const fresh = { ...ROW, line: 'Handed to Lidarr', ask_lidarr_again: false };
  const view = { mine: [ROW, other], waiting: [other, ROW] } as never;
  const out = withAnswer(view, fresh as never) as unknown as { mine: { id: number; line: string }[]; waiting: { id: number; line: string }[] };
  assert.deepEqual(out.mine.map((r) => [r.id, r.line]), [[7, 'Handed to Lidarr'], [8, 'Soulseek searches for it']]);
  assert.deepEqual(out.waiting.map((r) => [r.id, r.line]), [[8, 'Soulseek searches for it'], [7, 'Handed to Lidarr']]);
  assert.equal((withAnswer({ mine: [other], waiting: null } as never, fresh as never) as unknown as { waiting: null }).waiting, null);
});
