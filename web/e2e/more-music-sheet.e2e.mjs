// e2e: stand-in
// The queue sheet's More music pill opens its sheet in every state it can be in (PB-17's way in, ios/SPEC.md).
//
// Why this exists: the iPhone app's UI test cannot open that sheet while the pill reads `More music: ∞ Similar`, and
// three runs went looking for the cause in the page (ios/PLAN.md, S8). This test settles the page's half: every state of
// the pill — Off, Autoplay Random, Autoplay Similar, Radio `Similar to the track`, Radio `Same artist` — opens a dialog
// named `More music`, the two `Similar` states really do mount `Similar by` (the only part that differs between them and
// the rest), and the page throws nothing of its own. So the state is not what stops the sheet in the app.
//
// `// e2e: stand-in` because it reads the page's own modules through Vite's dev paths (`/src/lib/localPlayer.svelte.ts`)
// to set the states, which a built server does not serve; it calls none of `/api/standin/`.
//
// The engine is Playwright's Chromium by default and WebKit on request — the app is a `WKWebView`, so the WebKit run is
// the one that speaks to it:
//
//   pnpm run e2e:standin e2e/more-music-sheet.e2e.mjs
//   ENGINE=webkit CHROMIUM=<a chromium> pnpm run e2e:standin e2e/more-music-sheet.e2e.mjs
//
// (the stand-in runner insists on a Chromium being named even when the test launches WebKit itself).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { chromium, webkit } from 'playwright-core';
import { inModule, signIn } from './browser.mjs';

const COPY = 'cratarr//incoming';
const song = (id) => ({ entry: `e-${id}`, source: 'cratarr', id, name: `Song ${id}`, artist: 'Orbit Lane', album: null, album_id: null, duration_secs: 200, from: COPY });
const QUEUE = {
  id: 'q-kept',
  name: 'On the road',
  renamed: false,
  updated: 1,
  tracks: [song('a'), song('b')],
  index: 0,
  position: 42,
  playing: true,
  shuffled: false,
  repeat: 'off',
  radio: false,
  radioBy: 'track',
  radioCount: 5,
  skipFavourites: false,
  autoplay: null,
  ahead: true,
};

const PLAYER = '/src/lib/localPlayer.svelte.ts';
/** The pill's own name for itself: `More music: Off`, `More music: ∞ Similar`, `More music: Radio, same artist`. */
const pillLabel = (page) => page.evaluate(() => document.querySelector('[aria-label^="More music:"]')?.getAttribute('aria-label') ?? null);
/** The sheet is a `MenuSheet`: a dialog whose `aria-label` is its own name. */
const SHEET = '[role="dialog"][aria-label="More music"]';
const sheetUp = (page) => page.evaluate((sel) => !!document.querySelector(sel), SHEET);
/** `Similar by` is mounted for Radio `Similar to the track` and for Autoplay `Similar`, and for nothing else. */
const similarByShown = (page) =>
  page.evaluate(() => [...document.querySelectorAll('button')].some((b) => b.textContent?.trim().startsWith('Similar by')));

/** Closed the way a person closes it: the backdrop above the sheet. */
const closeSheet = async (page) => {
  await page.mouse.click(8, 8);
  await page.waitForSelector(SHEET, { state: 'detached', timeout: 8_000 }).catch(() => {});
};

let d;
let engine;
before(async () => {
  const want = process.env.ENGINE ?? 'chromium';
  engine = want === 'webkit' ? await webkit.launch() : await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  // A phone's width: the pill floats where the queue ends, and the player is a sheet rather than a side panel.
  d = { browser: engine, page: await engine.newPage({ viewport: { width: 390, height: 844 } }), errors: [] };
  d.page.on('pageerror', (e) => d.errors.push(String(e)));
});
after(async () => {
  // Torn down first: an assertion here would otherwise leave the browser to `--test-force-exit`.
  await engine?.close();
  // The stand-in sends no CORS headers on the routes it does not implement, and WebKit refuses those fetches outright
  // ("due to access control checks"); that refusal is the stand-in's gap, not the page's, so it is not what this test is
  // about. Anything else the page throws is.
  const threw = d.errors.filter((e) => !e.includes('due to access control checks'));
  assert.deepEqual(threw, [], `the page threw nothing: ${threw.join(' | ')}`);
});

test('the More music pill opens its sheet in every state', async () => {
  const page = d.page;
  const local = (fn) => inModule(page, PLAYER, fn);

  await signIn(page, 'ann');
  await page.evaluate((q) => localStorage.setItem('cratarr-queue-now@ann', JSON.stringify(q)), QUEUE);
  await page.reload();

  // The queue sheet: the player's own Queue control, reached through the bar when the player is not already up. The bar
  // arrives once the page has taken the kept queue up, so waiting for it is waiting for the queue.
  const queue = page.locator('[aria-label="Queue"]').first();
  const up = await queue
    .waitFor({ state: 'visible', timeout: 8000 })
    .then(() => true)
    .catch(() => false);
  if (!up) await page.locator('[aria-label^="Open the player"]').first().click({ timeout: 25_000 });
  await queue.waitFor({ state: 'visible', timeout: 20_000 });
  await queue.click();
  await page.waitForSelector('[aria-label^="More music:"]', { timeout: 10_000 });

  /** One state: set it, read the pill's exact name, press the pill, and require the sheet. */
  const opens = async (name, set, named, mountsSimilarBy) => {
    await local(set);
    // The pill's name is the state, and it moves when the page has taken the setting: waited for, not slept to.
    await page
      .waitForFunction((want) => document.querySelector('[aria-label^="More music:"]')?.getAttribute('aria-label') === want, `More music: ${named}`, {
        timeout: 10_000,
      })
      .catch(() => {});
    assert.equal(await pillLabel(page), `More music: ${named}`, `${name}: the pill does not name the state it is in`);
    if (await sheetUp(page)) await closeSheet(page);
    await page.locator('[aria-label^="More music:"]').first().click({ timeout: 10_000 });
    const appeared = await page
      .waitForSelector(SHEET, { timeout: 8_000 })
      .then(() => true)
      .catch(() => false);
    assert.ok(appeared, `${name}: pressing "More music: ${named}" opened no More music sheet`);
    // Inside the sheet, where the row lives: the two `Similar` states mount it, the others do not.
    assert.equal(await similarByShown(page), mountsSimilarBy, `${name}: Similar by is ${mountsSimilarBy ? 'missing' : 'shown'} in the sheet`);
    await closeSheet(page);
  };

  await opens(
    'off',
    (m) => {
      m.setRadio(false);
      m.setAutoplay('stop');
    },
    'Off',
    false,
  );
  await opens('autoplay random', (m) => m.setAutoplay('random'), '∞ Random', false);
  // The state the app's own test is stuck in.
  await opens('autoplay similar', (m) => m.setAutoplay('similar'), '∞ Similar', true);
  await opens(
    'radio, similar to the track',
    (m) => {
      m.setAutoplay('stop');
      m.setRadio(true, { by: 'track' });
    },
    'Radio',
    true,
  );
  await opens('radio, same artist', (m) => m.setRadio(true, { by: 'artist' }), 'Radio, same artist', false);

  // Given back: the state is the account's, and a later run on this profile starts from what this one leaves.
  await local((m) => {
    m.setRadio(false);
    m.setAutoplay('stop');
  });
  await page
    .waitForFunction(() => document.querySelector('[aria-label^="More music:"]')?.getAttribute('aria-label') === 'More music: Off', null, { timeout: 10_000 })
    .catch(() => {});
  assert.equal(await pillLabel(page), 'More music: Off');
});
