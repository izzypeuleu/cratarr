// SCENARIOS-PF PF1 (the owner, 2026-12-06: records spun and stopped with no word on the screen): a play the server refuses says
// so in one line, "<Record> did not start: <why>.", in the error tone, and is logged with the record and its reason. The line goes
// to the server's log through the page's one route (`POST /api/log/page`, its `play` part: record, track, reason), even where the
// server logged its refusal already: a refusal and a play that did not start are two events. One line on screen: the caller's own
// "Could not start playing" never shows over it. Red first: the page shows the server's words alone, or nothing of the record,
// and sends no play line.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { fromRest, player, settle } from '../harness/fakeStream.ts';

const { local } = player;
const { toast } = await import('../../src/lib/toast.svelte.ts');
const { playListedAlbum } = await import('../../src/lib/albums.svelte.ts');
const { playCollection } = await import('../../src/lib/play.svelte.ts');
const { startingPlay } = await import('../../src/lib/didNotStart.ts');

type Sent = { words: string; where: string; at: number; play?: { record: string; track?: string | null; reason: string } };
const sent: Sent[] = [];
const refusals: Record<string, string> = {};
const streamed = globalThis.fetch;
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  const url = new URL(String(input), 'http://cratarr.test');
  const key = `${init?.method ?? 'GET'} ${url.pathname}`;
  if (key === 'POST /api/log/page') {
    sent.push(JSON.parse(String(init!.body)));
    return new Response(null, { status: 204 });
  }
  const refused = refusals[key];
  if (refused) return new Response(JSON.stringify({ error: refused }), { status: 409, headers: { 'content-type': 'application/json' } });
  return streamed(input, init);
}) as typeof fetch;

const plays = () => sent.filter((s) => s.play);

beforeEach(async () => {
  await fromRest();
  sent.length = 0;
  for (const k of Object.keys(refusals)) delete refusals[k];
  toast.dismiss();
});

test("a record's cover play the server can't read says it did not start, and logs the record", async () => {
  refusals['GET /api/albums/cratarr/al-7'] = 'The server could not read this album.';
  await playListedAlbum('cratarr', { id: 'al-7', title: 'Late Set' });
  await settle();
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Late Set did not start: The server could not read this album.', 'error']);
  assert.equal(local.queue.length, 0, 'nothing queued');
  assert.equal(plays().length, 1, `one play line: ${JSON.stringify(sent)}`);
  const [p] = plays();
  assert.deepEqual(p.play, { record: 'al-7', track: null, reason: 'refused' });
  assert.equal(p.words, 'Late Set did not start: The server could not read this album.');
});

test("a record's Play the server refuses: one line, the caller's own never over it, the play logged though the server said its words", async () => {
  refusals['POST /api/play'] = 'Nothing in it can be played.';
  await playCollection({ kind: 'album', source: 'cratarr', id: 'al-8' }, 'play', 'Night Walks').catch((e) => toast.fail(e, 'Could not start playing'));
  await settle();
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Night Walks did not start: Nothing in it can be played.', 'error']);
  assert.equal(plays().length, 1, `one play line: ${JSON.stringify(sent)}`);
  assert.deepEqual(plays()[0].play, { record: 'al-8', track: null, reason: 'refused' });
});

test("the app couldn't play what the page handed it (PF11): one line naming the record, logged once, though the report comes again", async () => {
  startingPlay('Late Set', 'al-7');
  const notStarted = { seq: 41, reason: 'app', why: 'none of its tracks play in this mode', track: 'tr-1' };
  player.reportedBy({ index: -1, paused: true, notStarted });
  player.reportedBy({ index: -1, paused: true, notStarted });
  await settle();
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Late Set did not start: the app could not play it (none of its tracks play in this mode).', 'error']);
  assert.equal(plays().length, 1, `once: ${JSON.stringify(sent)}`);
  assert.deepEqual(plays()[0].play, { record: 'al-7', track: 'tr-1', reason: 'app' });
  // The next play that does not start is said again.
  toast.dismiss();
  player.reportedBy({ index: -1, paused: true, notStarted: { ...notStarted, seq: 42 } });
  await settle();
  assert.equal(plays().length, 2);
});

test('the app held the first track for the network (PF4): said at once, and the line goes once it plays', async () => {
  startingPlay('Late Set', 'al-7');
  player.reportedBy({ index: 0, paused: false, starting: true, notStarted: { seq: 51, reason: 'stream-unreached', why: 'Cratarr did not answer', track: 'tr-1', name: null } });
  await settle();
  assert.deepEqual([toast.current?.text, toast.current?.tone], ['Late Set did not start: Cratarr did not answer; it plays when it does.', 'error']);
  assert.deepEqual(plays()[0].play, { record: 'al-7', track: 'tr-1', reason: 'stream-unreached' });
  player.reportedBy({ index: 0, paused: false, notStarted: null });
  await settle();
  assert.equal(toast.current, null, 'never "did not start" over music');
});

test("the player's own error on the first track (PF7), and a play from Cratarr named by the app", async () => {
  startingPlay('Late Set', 'al-7');
  player.reportedBy({ index: -1, paused: true, notStarted: { seq: 61, reason: 'player-error', why: 'ERROR_CODE_DECODING_FAILED', track: 'tr-1', name: null } });
  await settle();
  assert.equal(toast.current?.text, 'Late Set did not start: the player failed (ERROR_CODE_DECODING_FAILED).');
  assert.deepEqual(plays()[0].play, { record: 'al-7', track: 'tr-1', reason: 'player-error' });
  player.reportedBy({ index: -1, paused: true, notStarted: { seq: 62, reason: 'app', why: 'it has no tracks', track: null, name: 'Night Walks' } });
  await settle();
  assert.equal(toast.current?.text, 'Night Walks did not start: the app could not play it (it has no tracks).');
  // A code the page does not know is the app's.
  player.reportedBy({ index: -1, paused: true, notStarted: { seq: 63, reason: 'made-up', why: 'x', track: null, name: null } });
  await settle();
  assert.equal(plays().at(-1)?.play?.reason, 'app');
});
