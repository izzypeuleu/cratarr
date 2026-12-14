// The player over the panel, never in its place (0.19's page changes; the owner, 2026-12-04, on a wide window). The player brought
// into the panel's area is drawn over what the panel shows, which stays (no reload of it when the player folds). Made full window,
// a swipe down always brings the mini-player back, and the panel shows beside the page as it was: its place, its width, its view;
// never full window because the player was. The player and the panel keep their own states: putting the panel back beside the
// page never brings the player with it. A record's panel (its one track, Noon), the player on a queue kept on the device (as
// e2e/queue keeps one); Cratarr's answers the test's (context.route; service workers blocked).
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
let width = 0;

test("the player brought into the panel's area is drawn over what the panel shows, which stays", async () => {
  await inModule(page, '/src/lib/panel.svelte.ts', (m, s) => m.viewOver(s), `album:cratarr/${ID}`);
  await page.waitForFunction(() => [...document.querySelectorAll('aside.player-side li')].some((li) => li.textContent?.includes('Noon')), null, { timeout: 20_000 });
  await page.evaluate(() => (window.__row = [...document.querySelectorAll('aside.player-side li')].find((li) => li.textContent?.includes('Noon'))));
  width = (await where()).width;
  await page.locator('.mini-dock [aria-label^="Open the player"]').first().click();
  await page.locator('aside.player-side .player.in-sidebar').waitFor({ state: 'visible', timeout: 10_000 });
  await page.waitForTimeout(600);
  assert.equal((await where()).same, true, "under the player, the panel's view stays, not unmade");
  await page.locator('aside.player-side button[aria-label="Fold the player"]').click();
  await page.waitForTimeout(800);
  const folded = await where();
  assert.equal(folded.playerBeside, false, 'folded');
  assert.equal(folded.same, true, "the panel's view as it was, not made again");
});

test('made full window, a swipe down brings the mini-player back and the panel beside the page as it was', async () => {
  if (!(await where()).playerBeside) await page.locator('.mini-dock [aria-label^="Open the player"]').first().click();
  await page.locator('aside.player-side .player.in-sidebar').waitFor({ state: 'visible', timeout: 10_000 });
  // A moment, as a hand takes: the mini-player's tap eats the click that follows it for half a second (lib/MiniPlayer).
  await page.waitForTimeout(700);
  await page.locator('aside.player-side .player.in-sidebar button[aria-label="Over the page"]').click();
  await page.waitForTimeout(800);
  assert.equal((await where()).over, true, 'the player full window');
  // A swipe down on the player.
  const head = await page.locator('.player:not(.in-sidebar) header').first().boundingBox();
  const x = head.x + head.width / 4;
  const y = head.y + Math.min(head.height / 2, 120);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x, y + 120, { steps: 6 });
  await page.mouse.move(x, y + 260, { steps: 6 });
  await page.mouse.up();
  await page.waitForTimeout(1000);
  assert.deepEqual(await where(), { beside: 'Playlist', width, layer: false, mini: true, over: false, playerBeside: false, same: true }, 'the mini-player; the panel beside the page, its width, its view as it was');
});

test("putting the panel over the page and back beside it leaves the player as the mini-player", async () => {
  // Over the page first where it is beside it (the owner's case: the panel left over the page, the sidebar button pressed).
  if (!(await where()).layer) {
    await page.locator('aside.player-side button[aria-label="Over the page"]').click();
    await page.waitForTimeout(800);
  }
  await page.locator('.playlist-layer button[aria-label="Beside the page"]').click();
  await page.waitForTimeout(800);
  const n = await where();
  assert.equal(n.beside, 'Playlist', `the panel beside the page, not the player (${JSON.stringify(n)})`);
  assert.equal(n.playerBeside, false, 'the player not brought into the panel');
  assert.equal(n.mini, true, 'the mini-player');
});

/** Until `ask` (run in the page) says so, asked every 250 ms by evaluate: while the visuals draw, Playwright's own waits (a
 *  locator's, waitForFunction's) never answer here, though the page does. */
async function seen(ask, what, ms = 10_000) {
  const end = Date.now() + ms;
  while (!(await page.evaluate(ask))) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((go) => setTimeout(go, 250));
  }
}

test("the visuals docked beside the page are drawn over the panel, which stays as it was, and closing them shows it again", async () => {
  const SHOWN = '/src/lib/visuals/shown.svelte.ts';
  await inModule(page, '/src/lib/panel.svelte.ts', (m, s) => m.viewOver(s), `album:cratarr/${ID}`);
  await page.waitForFunction(() => [...document.querySelectorAll('aside.player-side li')].some((li) => li.textContent?.includes('Noon')), null, { timeout: 20_000 });
  await page.evaluate(() => (window.__row = [...document.querySelectorAll('aside.player-side li')].find((li) => li.textContent?.includes('Noon'))));
  const before = await where();
  assert.equal(before.beside, 'Playlist', JSON.stringify(before));
  // Docked: beside the page, in the panel's area.
  await inModule(page, SHOWN, (m) => void ((m.visuals.side = true), (m.visuals.open = true)));
  await seen(() => !!document.querySelector('aside.player-side .over-panel .visuals.docked'), 'the visuals docked over the panel');
  await page.waitForTimeout(800);
  const docked = await page.evaluate(() => {
    const side = document.querySelector('aside.player-side').getBoundingClientRect();
    const v = document.querySelector('.over-panel .visuals.docked').getBoundingClientRect();
    const under = document.querySelector('aside.player-side .under');
    const mid = document.elementFromPoint(side.left + side.width / 2, side.top + side.height / 2);
    return {
      covers: Math.abs(v.left - side.left) <= 1 && Math.abs(v.width - side.width) <= 1,
      inert: !!under?.inert,
      hidden: under?.getAttribute('aria-hidden') === 'true',
      onTop: !!mid?.closest('.visuals'),
      elsewhere: [...document.querySelectorAll('.visuals')].filter((e) => !e.closest('.over-panel')).length,
    };
  });
  assert.deepEqual(docked, { covers: true, inert: true, hidden: true, onTop: true, elsewhere: 0 }, 'the visuals over the panel, in its place only; the panel under them out of reach');
  assert.equal((await where()).same, true, "the panel's view kept under the visuals, not made again");
  // Closed: the panel as it was, reachable again. The visuals' controls hide 3 s after they show, so a mouse moved over
  // them first shows them again, as a person's would, then Close is pressed.
  await page.evaluate(() => document.querySelector('.over-panel .visuals').dispatchEvent(new PointerEvent('pointermove', { pointerType: 'mouse', bubbles: true })));
  await seen(() => !!document.querySelector('.over-panel .visuals button[aria-label="Close the visuals"]'), 'the visuals\' Close shown');
  await page.evaluate(() => document.querySelector('.over-panel .visuals button[aria-label="Close the visuals"]').click());
  await seen(() => !document.querySelector('.over-panel'), 'the visuals gone');
  const after = await where();
  assert.deepEqual({ beside: after.beside, width: after.width, same: after.same }, { beside: 'Playlist', width: before.width, same: true }, 'the panel beside the page, its width, its view as it was');
  assert.equal(await page.evaluate(() => !!document.querySelector('aside.player-side .under')?.inert), false, 'the panel reachable again');
});
