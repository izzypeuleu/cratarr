// e2e: stand-in (it drives the stand-in through its own address or reads the stand-in's own data: a real Cratarr has neither)
// Announcements on the page's own player (lib/announcer; the app's Announcer.kt): Cratarr's Command::Announce {url, id}, sent by
// the stand-in to the page connected as a player. While music plays, the clip plays in the page's audio graph and the music's
// gain follows its loudness: down at the duck under the speech, back up after it; the player's report says `playing`, then
// `done` with its timeline. A clip that cannot be read: `failed`, with why, the music never ducked. A second while one plays
// waits its turn. Nothing playing: the clip alone, after a short silence. The music is silent MP3 frames (the stand-in has no
// streams); the clip a tone, then silence (page.route: the clip's address is the test's).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const PLAYER = '/src/lib/localPlayer.svelte.ts';
const ANNOUNCER = '/src/lib/announcer.svelte.ts';

/** Silent MPEG-1 Layer III, 128 kbps, 44.1 kHz, stereo: frames of a header and nothing, which decode as silence. */
function silentMp3(seconds) {
  const frame = new Uint8Array(417);
  frame.set([0xff, 0xfb, 0x90, 0x00]);
  const n = Math.ceil((seconds * 44100) / 1152);
  const out = new Uint8Array(n * 417);
  for (let i = 0; i < n; i++) out.set(frame, i * 417);
  return Buffer.from(out);
}
/** A WAV clip: a tone for `loudMs` (speech, as the mixer hears it), then silence to `ms`. Mono, 16-bit, 24 kHz. */
function clipWav(ms, loudMs) {
  const rate = 24_000;
  const frames = (rate * ms) / 1000;
  const b = Buffer.alloc(44 + frames * 2);
  b.write('RIFF', 0);
  b.writeUInt32LE(36 + frames * 2, 4);
  b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20);
  b.writeUInt16LE(1, 22);
  b.writeUInt32LE(rate, 24);
  b.writeUInt32LE(rate * 2, 28);
  b.writeUInt16LE(2, 32);
  b.writeUInt16LE(16, 34);
  b.write('data', 36);
  b.writeUInt32LE(frames * 2, 40);
  for (let f = 0; f < frames; f++) b.writeInt16LE(f < (rate * loudMs) / 1000 ? Math.round(12_000 * Math.sin((2 * Math.PI * 440 * f) / rate)) : 0, 44 + f * 2);
  return b;
}

const song = (id) => ({ entry: `e-${id}`, source: 'cratarr', id, name: `Song ${id}`, artist: 'Orbit Lane', album: null, album_id: null, duration_secs: 300 });
const QUEUE = { id: 'q-kept', name: 'On the road', renamed: false, updated: 1, tracks: [song('a'), song('b')], index: 0, position: 0, playing: false, shuffled: false, repeat: 'off', radio: false, radioBy: 'track', radioCount: 5, skipFavourites: false, autoplay: null, ahead: true };

let d;
let context;
let page;
before(async () => {
  d = await device();
  context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block' });
  page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  const mp3 = silentMp3(300);
  await context.route(/\/api\/stream\//, (route) => route.fulfill({ status: 200, headers: { 'content-type': 'audio/mpeg', 'x-duration-ms': '300000' }, body: mp3 }));
  const speech = clipWav(1500, 1000);
  await context.route(/\/e2e-clip\/speech\.wav$/, (route) => route.fulfill({ status: 200, headers: { 'content-type': 'audio/wav' }, body: speech }));
  await context.route(/\/e2e-clip\/missing\.wav$/, (route) => route.fulfill({ status: 404, body: 'Not found' }));
  await page.evaluate((q) => localStorage.setItem('cratarr-queue-now@ann', JSON.stringify(q)), QUEUE);
  await page.goto(`${PAGE}/#/home`);
  await page.reload();
  await page.waitForTimeout(2000);
  // A touch: the browser lets the page make sound only after one.
  await page.mouse.click(5, 5);
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await context?.close();
  await d.browser.close();
});

/** Cratarr's command to the page's player. */
const send = (command) => page.evaluate((c) => fetch('/api/standin/command', { method: 'POST', body: JSON.stringify(c) }).then((r) => r.json()), command);
/** The announce states the page reported for `id`, in order, each once. */
async function statesOf(id) {
  const reports = await page.evaluate(() => fetch('/api/standin/reports').then((r) => r.json()));
  const out = [];
  for (const r of reports) if (r.announce?.id === id && out.at(-1)?.state !== r.announce.state) out.push(r.announce);
  return out;
}
/** `ask()` again every 50 ms until `ok`; past `ms`, a failure saying `what` and the last answer. */
async function until(ask, ok, what, ms = 15_000) {
  const end = Date.now() + ms;
  for (;;) {
    const now = await ask();
    if (ok(now)) return now;
    if (Date.now() > end) assert.fail(`${what}: ${JSON.stringify(now)}`);
    await new Promise((go) => setTimeout(go, 50));
  }
}
const duck = () => inModule(page, ANNOUNCER, (m) => m.duckNow());
const playing = () => inModule(page, PLAYER, (m) => m.local.index >= 0 && !m.local.paused);
/** The duck's lowest and its last, sampled while `id` is announced, until it is reported done or failed. */
async function duckWhile(id) {
  let low = 1;
  let last = 1;
  const end = Date.now() + 15_000;
  while (Date.now() < end) {
    last = await duck();
    low = Math.min(low, last);
    const s = await statesOf(id);
    if (s.some((x) => x.state === 'done' || x.state === 'failed')) break;
    await new Promise((go) => setTimeout(go, 40));
  }
  return { low, last: await duck() };
}

test('music playing: the clip in the mix, the music down under its speech and back up; playing, then done with its timeline', async () => {
  await inModule(page, PLAYER, (m) => m.togglePlay());
  await until(playing, (p) => p, 'the music plays');
  await page.waitForTimeout(1000);
  await send({ command: 'announce', url: '/e2e-clip/speech.wav', id: 'a1' });
  const d1 = await duckWhile('a1');
  const s = await until(() => statesOf('a1'), (x) => x.at(-1)?.state === 'done' || x.at(-1)?.state === 'failed', 'a1 reported done');
  assert.deepEqual(s.map((x) => x.state), ['playing', 'done'], JSON.stringify(s));
  assert.ok(d1.low <= 0.2 + 0.02, `the music down at the duck under the speech (lowest ${d1.low})`);
  assert.ok(d1.last >= 0.999, `and back up after it (${d1.last})`);
  const t = s.at(-1).timeline;
  assert.ok(t && t.clip_ms >= 1400 && t.clip_ms <= 1600, `the clip's length: ${JSON.stringify(t)}`);
  for (const k of ['started_ms', 'ducked_ms', 'speech_end_ms', 'released_ms', 'done_ms']) assert.equal(typeof t[k], 'number', `${k}: ${JSON.stringify(t)}`);
  assert.ok(t.started_ms <= t.ducked_ms && t.ducked_ms < t.speech_end_ms && t.speech_end_ms <= t.released_ms && t.released_ms <= t.done_ms, `in order: ${JSON.stringify(t)}`);
  assert.equal(t.gave_up, false);
  assert.ok(await playing(), 'the music plays on');
});

test("a clip that can't be read: failed, with why; the music never ducked", async () => {
  await send({ command: 'announce', url: '/e2e-clip/missing.wav', id: 'a2' });
  const d2 = await duckWhile('a2');
  const s = await until(() => statesOf('a2'), (x) => x.at(-1)?.state === 'failed' || x.at(-1)?.state === 'done', 'a2 reported');
  assert.equal(s.at(-1).state, 'failed', JSON.stringify(s));
  assert.ok(typeof s.at(-1).error === 'string' && s.at(-1).error.length > 0, `with why: ${JSON.stringify(s.at(-1))}`);
  assert.ok(d2.low >= 0.999, `never ducked (lowest ${d2.low})`);
});

test('a second while one plays waits its turn', async () => {
  await send({ command: 'announce', url: '/e2e-clip/speech.wav', id: 'b1' });
  await send({ command: 'announce', url: '/e2e-clip/speech.wav', id: 'b2' });
  await until(() => statesOf('b2'), (x) => x.at(-1)?.state === 'done' || x.at(-1)?.state === 'failed', 'b2 reported done', 20_000);
  const reports = await page.evaluate(() => fetch('/api/standin/reports').then((r) => r.json()));
  const at = (id, state) => reports.findIndex((r) => r.announce?.id === id && r.announce.state === state);
  assert.ok(at('b1', 'done') >= 0 && at('b2', 'playing') > at('b1', 'done'), `b2 playing only after b1 done (${at('b1', 'done')}, ${at('b2', 'playing')})`);
  assert.equal((await statesOf('b2')).at(-1).state, 'done');
});

test('nothing playing: the clip alone, after a short silence, nothing ducked', async () => {
  await inModule(page, PLAYER, (m) => m.togglePlay());
  await until(playing, (p) => !p, 'the music paused');
  await send({ command: 'announce', url: '/e2e-clip/speech.wav', id: 'c1' });
  const s = await until(() => statesOf('c1'), (x) => x.at(-1)?.state === 'done' || x.at(-1)?.state === 'failed', 'c1 reported done');
  assert.deepEqual(s.map((x) => x.state), ['playing', 'done'], JSON.stringify(s));
  const t = s.at(-1).timeline;
  assert.ok(t.started_ms >= 400, `after the wake's silence: ${JSON.stringify(t)}`);
  assert.equal(t.ducked_ms, undefined, 'nothing ducked');
  assert.ok(!(await playing()), 'the music not started by it');
});
