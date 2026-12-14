// 0.19.4 (the owner, 2026-12-11, from the tablet): "There is a desync between the context menu saying requested and the action
// row not having replaced the plus symbol with the requested symbol." A Bandcamp album now playing, its page's action row offering
// Want (⊕) while its sheet said Requested: each read the album's Want once through its own lib/bandcampWant, and a Want through
// one was never told to the other, nor to itself. One state per album page, which every view reads.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';
import { flushSync, runes } from '../harness/runes.ts';

type Want = { entry: { asked: boolean; may: boolean; run: () => Promise<void> } | null };
type Fixture = {
  shown: (a: { page: string; artist: string; album: string }) => { sheet: Want; row: Want; stop: () => void };
  emit: (name: string, data: unknown) => void;
};
const { shown, emit } = await runes<Fixture>(new URL('../harness/want-fixture.svelte.ts', import.meta.url));

const PAGE = 'https://lauge.bandcamp.com/album/terrene-24bit';
const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { 'Content-Type': 'application/json' } });
/** Cratarr as it answers: the album no suggestion, its view saying whether the account asked for it, Want asking for it. */
const server = { asked: false, wants: 0, views: 0 };
(globalThis as { fetch: unknown }).fetch = async (path: string, init?: RequestInit) => {
  if (path === '/api/discover') return json({ found: { albums: [] }, requests: {}, may_request: true });
  if (path.startsWith('/api/albums/bandcamp/')) {
    server.views++;
    return json({ artist: 'LAUGE & AES DANA', title: 'Terrene (24bit)', record: null, release_group: null, request: server.asked ? { status: 'pending' } : null });
  }
  if (path === '/api/requests/want' && init?.method === 'POST') {
    server.wants++;
    server.asked = true;
    return json({ request: { status: 'pending' } });
  }
  return json({});
};
const settle = async () => {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
};

test("a Want through the album's sheet shows as Requested in its page's action row too", async () => {
  const { sheet, row, stop } = shown({ page: PAGE, artist: 'LAUGE & AES DANA', album: 'Terrene (24bit)' });
  await settle();
  assert.deepEqual([sheet.entry?.asked, row.entry?.asked], [false, false], 'not asked for yet: Want in both');
  await sheet.entry!.run();
  await settle();
  assert.equal(server.wants, 1, 'asked for once');
  assert.equal(sheet.entry?.asked, true, 'the sheet says Requested');
  assert.equal(row.entry?.asked, true, 'and so does the row, never Want beside it');
  stop();
});

// 0.19.4 (the owner, 2026-12-11: the whole entry, the other device included): a Want made on another device reaches an album
// already showing here once Cratarr says the account's requests changed (`changed { area: 'requests' }`), never by itself.
test('a request made on another device shows as Requested once Cratarr says the requests changed', async () => {
  server.asked = false;
  const { sheet, row, stop } = shown({ page: PAGE, artist: 'LAUGE & AES DANA', album: 'Terrene (24bit)' });
  await settle();
  assert.deepEqual([sheet.entry?.asked, row.entry?.asked], [false, false], 'not asked for yet: Want in both');
  server.asked = true;
  const views = server.views;
  emit('changed', { area: 'preferences' });
  await settle();
  assert.equal(server.views, views, 'another area changed: nothing read');
  emit('changed', { area: 'requests' });
  await settle();
  assert.deepEqual([sheet.entry?.asked, row.entry?.asked], [true, true], 'the requests changed: read again, Requested in both');
  assert.equal(server.views, views + 1, 'read once for both views');
  stop();
});
