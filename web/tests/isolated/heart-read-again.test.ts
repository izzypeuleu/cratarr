// The playing track's favourite, asked for as the track starts (its heart, its menu's Favourite). A first ask lost on its way (a phone
// on mobile data) was never made again: the menu left Favourite out until another track played. Now a lost ask is made again as soon
// as Cratarr answers anything, and meanwhile the menu keeps the entry in its place, disabled. An answer of the server's that refuses
// it is final: that track has no heart.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';

/** How the asks for a track's state are answered: lost, the server too busy, refused by it, or with its favourite. */
let how: 'lost' | 'busy' | 'refused' | 'answered' = 'answered';
const asked: string[] = [];
globalThis.fetch = (async (input: string) => {
  asked.push(new URL(String(input), 'http://cratarr.test').pathname);
  if (how === 'lost') throw new TypeError('Failed to fetch');
  if (how === 'busy') return new Response('', { status: 503 });
  const said = how === 'refused' ? { error: 'That track is not on a connected server.' } : { addable: true, album_id: null, favorite: true, playlists: [], info: null };
  return new Response(JSON.stringify(said), { status: how === 'refused' ? 409 : 200, headers: { 'content-type': 'application/json' } });
}) as typeof fetch;

const { favoriteUnread, followTrack, localState } = await import('../../src/lib/player/localState.svelte.ts');
const { reached } = await import('../../src/lib/reach.svelte.ts');
const { heartEntry } = await import('../../src/lib/subjectSheet.ts');

/** The playing track's Favourite in its menu, as the page draws it. */
const entry = () => heartEntry(localState.view?.favorite, favoriteUnread());
const settle = () => new Promise<void>((done) => setImmediate(() => setImmediate(done)));
const plays = (id: string, source = 'cratarr') => followTrack({ source, id });

beforeEach(async () => {
  how = 'answered';
  followTrack(undefined);
  await settle();
  asked.length = 0;
});

for (const lost of ['lost', 'busy'] as const) {
  test(`${lost}: a favourite not answered is asked for again once Cratarr answers, its entry waiting in its place`, async () => {
    how = lost;
    plays('tr-1');
    await settle();
    assert.equal(asked.length, 1);
    assert.equal(entry(), 'waiting', 'kept in its place, disabled');
    how = 'answered';
    reached();
    await settle();
    assert.equal(entry(), 'known', 'read once Cratarr answered');
    assert.equal(asked.length, 2);
    reached();
    await settle();
    assert.equal(asked.length, 2, 'known: not asked for again');
  });
}

test('while its first ask is on its way the entry waits in its place, and another answer asks no second time', async () => {
  plays('tr-2');
  assert.equal(entry(), 'waiting');
  reached();
  await settle();
  assert.equal(entry(), 'known');
  assert.equal(asked.length, 1);
});

test('a refusal is an answer: no entry, and not asked for again', async () => {
  how = 'refused';
  plays('tr-3');
  await settle();
  reached();
  await settle();
  assert.equal(entry(), null);
  assert.equal(asked.length, 1);
});

test("a lost ask is made again for what plays now, never for the track before, and the device's own music waits for none", async () => {
  how = 'lost';
  plays('tr-4');
  await settle();
  how = 'answered';
  plays('tr-5');
  await settle();
  reached();
  await settle();
  assert.deepEqual(asked, ['/api/track/cratarr/tr-4/playlists', '/api/track/cratarr/tr-5/playlists']);
  followTrack(undefined);
  plays('one.flac', 'device');
  assert.equal(entry(), null);
});
