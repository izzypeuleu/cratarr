// Leaving the player's full window or full screen puts back exactly what was there (0.19.1, the owner, 2026-12-08; 12-04: "the
// panel never inherits the player's"): the panel beside the page, its width, its view, and the browser's (or the window's) full
// screen as it was before the player took it. Seen on the desktop app on 0.19.0: the player made full screen, then minimised, left
// the panel in full screen. Both ways in (Over the page, Full screen), both ways out (the chevron, Esc). A record's panel, the
// player on a queue kept on the device, as e2e/player-over-panel.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const ID = 'al-9001';
const RECORD = { id: ID, title: 'Late Train OST', artist: 'Orbit Lane', year: 2005 };
const ROWS = [{ entry: 'e-0', file: 'Noon.mp3', id: 'tr-900', name: 'Noon', artist: 'Orbit Lane', album: RECORD.title, duration_secs: 200, missing: false, album_id: ID }];
const song = (id) => ({ entry: `e-${id}`, source: 'cratarr', id, name: `Song ${id}`, artist: 'Orbit Lane', album: null, album_id: null, duration_secs: 200 });
const QUEUE = { id: 'q-kept', name: 'On the road', renamed: false, updated: 1, tracks: [song('a'), song('b')], index: 0, position: 42, playing: false, shuffled: false, repeat: 'off', radio: false, radioBy: 'track', radioCount: 5, skipFavourites: false, autoplay: null, ahead: true };

let d;
let context;
let page;
before(async () => {
  d = await device();
  context = await d.browser.newContext({ viewport: { width: 1400, height: 900 }, serviceWorkers: 'block' });
  page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await context.route(new RegExp(`/api/albums/cratarr/${ID}(\\?|$)`), (route) =>
    route.fulfill({ json: { source: 'cratarr', id: ID, title: RECORD.title, artist: RECORD.artist, year: 2005, genres: [], format: 'MP3', bitrate_kbps: 320, rows: ROWS } }),
  );
  await page.evaluate((q) => localStorage.setItem('cratarr-queue-now@ann', JSON.stringify(q)), QUEUE);
  await page.goto(`${PAGE}/#/library`);
  await page.reload();
  await page.locator('aside.player-side').waitFor({ state: 'visible', timeout: 20_000 });
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await context?.close();
  await d.browser.close();
});

/** Where things are: the panel beside the page (its label, its width), over it (its layer), the mini-player, the player over
 *  everything, and whether the panel's track row marked at the start is still the one shown (never drawn again). */
const where = () =>
  page.evaluate(() => {
    const side = document.querySelector('aside.player-side');
    const row = [...document.querySelectorAll('aside.player-side li, .playlist-layer li')].find((li) => li.textContent?.includes('Noon'));
    return {
      beside: side ? side.getAttribute('aria-label') : null,
      width: side ? Math.round(side.getBoundingClientRect().width) : null,
      layer: !!document.querySelector('.playlist-layer'),
      mini: !!document.querySelector('.mini-dock'),
      over: [...document.querySelectorAll('.player')].some((p) => !p.classList.contains('in-sidebar') && p.getBoundingClientRect().width > 0),
      playerBeside: !!document.querySelector('aside.player-side .player.in-sidebar'),
      same: !!row && row === window.__row && row.isConnected,
    };
  });

/** The player brought into the panel beside the page, over the record it shows. */
async function playerBeside() {
  // Each case from the same start: not in full screen (one before may have left it on).
  if (await page.evaluate(() => !!document.fullscreenElement)) {
    await page.evaluate(() => document.exitFullscreen());
    await page.waitForTimeout(500);
  }
  await inModule(page, '/src/lib/panel.svelte.ts', (m, s) => m.viewOver(s), `album:cratarr/${ID}`);
  await page.waitForFunction(() => [...document.querySelectorAll('aside.player-side li')].some((li) => li.textContent?.includes('Noon')), null, { timeout: 20_000 });
  await page.evaluate(() => (window.__row = [...document.querySelectorAll('aside.player-side li')].find((li) => li.textContent?.includes('Noon'))));
  const was = await where();
  if (!was.playerBeside) await page.locator('.mini-dock [aria-label^="Open the player"]').first().click();
  await page.locator('aside.player-side .player.in-sidebar').waitFor({ state: 'visible', timeout: 10_000 });
  // The mini-player's tap eats the click that follows it for half a second (lib/MiniPlayer).
  await page.waitForTimeout(700);
  return was;
}

for (const into of ['Over the page', 'Full screen'])
  for (const out of ['the chevron', 'Esc'])
    test(`made full by ${into}, left by ${out}: the panel beside the page and the full screen as before`, async () => {
      const was = await playerBeside();
      const screenBefore = await page.evaluate(() => document.fullscreenElement?.tagName ?? null);
      await page.locator(`aside.player-side .player.in-sidebar button[aria-label="${into}"]`).click();
      await page.waitForTimeout(800);
      const full = await where();
      assert.equal(full.over, true, 'the player full window');
      if (into === 'Full screen') assert.equal(await page.evaluate(() => document.fullscreenElement?.tagName ?? null), 'HTML', 'the browser full screen');
      if (out === 'Esc') await page.keyboard.press('Escape');
      else await page.locator('.player:not(.in-sidebar) button[aria-label="Close the player"]').click();
      await page.waitForTimeout(1000);
      const back = await where();
      assert.deepEqual({ beside: back.beside, width: back.width, over: back.over, same: back.same }, { beside: 'Playlist', width: was.width, over: false, same: true }, 'the panel beside the page, its width, its view as before');
      assert.equal(await page.evaluate(() => document.fullscreenElement?.tagName ?? null), screenBefore, 'the full screen as before');
    });
