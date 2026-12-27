// e2e: stand-in
// The queue sheet's More music pill opens its sheet in every state it can be in (PB-17's way in, ios/SPEC.md).
//
// Why this exists: the iPhone app's UI test cannot open that sheet while the pill reads `More music: ∞ Similar`, and
// three runs went looking for the cause in the page (ios/PLAN.md, S8). This test settles the page's half: with the
// real page under Vite, every state of the pill — Off, Autoplay Random, Autoplay Similar, Radio `Similar to the
// track`, Radio `Same artist` — opens a dialog named `More music`, and the page throws nothing while doing it. So the
// state is not what stops the sheet in the app, and `SimilarBy` (the one part only the two `Similar` states mount) is
// not the suspect it looked like.
//
// The queue is the device's own (decision 0101, points 14 and 19), seeded as e2e/queue seeds it; the states are set
// through the player's own setters (`setRadio`, `setAutoplay`), which is what the sheet's own lanes call.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, signIn } from './browser.mjs';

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
const sheetUp = (page) => page.evaluate(() => !!document.querySelector('[role="dialog"][aria-label="More music"]'));

let d;
let context;
before(async () => {
  d = await device();
  // A phone's width: the pill floats where the queue ends, and the player is a sheet rather than a side panel.
  context = await d.browser.newContext({ viewport: { width: 390, height: 844 } });
  d.page = await context.newPage();
  d.page.on('pageerror', (e) => d.errors.push(String(e)));
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await context?.close();
  await d.browser.close();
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
  await page.waitForTimeout(1200);

  /** One state: set it, read the pill's name, press the pill, and require the sheet. */
  const opens = async (name, set, named) => {
    await local(set);
    await page.waitForTimeout(800);
    const label = await pillLabel(page);
    assert.ok(label?.includes(named), `${name}: the pill says ${JSON.stringify(label)}, not one naming ${named}`);
    if (await sheetUp(page)) {
      // Closed the way a person closes it: the backdrop above the sheet.
      await page.mouse.click(8, 8);
      await page.waitForTimeout(600);
    }
    await page.locator('[aria-label^="More music:"]').first().click({ timeout: 10_000 });
    await page.waitForTimeout(1200);
    assert.ok(await sheetUp(page), `${name}: pressing ${JSON.stringify(label)} opened no More music sheet`);
    await page.mouse.click(8, 8);
    await page.waitForTimeout(600);
  };

  await opens(
    'off',
    (m) => {
      m.setRadio(false);
      m.setAutoplay('stop');
    },
    'Off',
  );
  await opens('autoplay random', (m) => m.setAutoplay('random'), 'Random');
  // The state the app's own test is stuck in.
  await opens('autoplay similar', (m) => m.setAutoplay('similar'), '∞ Similar');
  await opens(
    'radio, similar to the track',
    (m) => {
      m.setAutoplay('stop');
      m.setRadio(true, { by: 'track' });
    },
    'Radio',
  );
  await opens('radio, same artist', (m) => m.setRadio(true, { by: 'artist' }), 'Radio, same artist');

  // Given back: the state is the account's, and a later run on this profile starts from what this one leaves.
  await local((m) => {
    m.setRadio(false);
    m.setAutoplay('stop');
  });
  await page.waitForTimeout(800);
  assert.equal(await pillLabel(page), 'More music: Off');
});
