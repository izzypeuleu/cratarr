// Arrived short (K7, the owner's ruling for 0.19.9): a Want whose copies are all placed for it and still short (the server's
// `accept`) says "Arrived short: {has} of {of} tracks" and offers Accept, to its asker and an administrator alike (only they
// read its story). A row partly there another way, still fetching, keeps "Partly there". Accept posts once and gives back
// its answer's undo (stateless, as Health's), for the toast: tests/isolated/request-posts.test.ts, where lib/api loads.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { RequestStory } from '../src/lib/api.ts';

const { standing } = await import('../src/lib/requestState.ts');
const { requestStory } = await import('../src/lib/requestStory.ts');

const said = () => 'now';
const ROW = {
  id: 7, user: 'alice', album_key: 'quiet lanes', artist_key: 'rowan fell', release_group: null, album: 'Quiet Lanes', artist: 'Rowan Fell',
  year: 2021, cover: null, at: 1, status: 'approved', reason: null, decided_by: null, decided_at: null, fetched: null, record: 42,
  hand_over_again: false, fetches: false, line: '', ask_lidarr_again: false,
};
const PART = { state: 'partly_there', has: 9, of: 12 };

test("a row that arrived short says so in K7's words; one partly there another way keeps its words", () => {
  assert.equal(standing({ ...ROW, state: PART, accept: true } as never, said), 'Arrived short: 9 of 12 tracks');
  assert.equal(standing({ ...ROW, state: PART, accept: false } as never, said), 'Partly there · 9 of 12');
  assert.equal(standing({ ...ROW, state: PART } as never, said), 'Partly there · 9 of 12');
});

test('its sheet offers Accept only where the server says so, to its asker and an administrator', () => {
  const story = (accept: boolean) =>
    ({ ...ROW, accept, state: PART, album_state: { state: 'looking' }, asked_at: 1 }) as unknown as RequestStory;
  for (const admin of [false, true]) {
    assert.ok(requestStory(story(true), admin, 2).actions.includes('accept'), `admin ${admin}`);
    assert.ok(!requestStory(story(false), admin, 2).actions.includes('accept'), `admin ${admin}`);
  }
});
