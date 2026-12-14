// The guest page's now playing shows its cover (the guest portal, 0.10): the server's `/api/guest/now` answers the cover beside the
// track (serve/guest.rs `now`: `{track, playing, position_ms, position_at, cover}`, the track as players hold it), signed.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { nowCover } = await import('../src/guest/now.ts');

/** `/api/guest/now` as the server answers it while the host plays. */
const now = {
  track: { source: 'cratarr', id: '1', name: 'So What', artist: 'Miles Davis', album: 'Kind of Blue', duration_ms: 540000 },
  playing: true,
  position_ms: 1000,
  position_at: 1_700_000_000_000,
  cover: '/s/abc/1700000000/api/cover/cratarr/1',
};

test("what plays now shows its cover, the one the server answers beside the track", () => {
  assert.equal(nowCover(now as never), '/s/abc/1700000000/api/cover/cratarr/1');
});

test('nothing playing, or a cover of none: no cover', () => {
  assert.equal(nowCover(null), null);
  assert.equal(nowCover({ track: null, playing: false, position_ms: 0, position_at: 0, cover: null } as never), null);
  assert.equal(nowCover({ ...now, cover: null } as never), null);
});
