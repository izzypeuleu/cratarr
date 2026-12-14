// A Bandcamp album's Want and Requested as one state (0.19.4; the owner, 2026-12-11, from the tablet: "There is a desync between
// the context menu saying requested and the action row not having replaced the plus symbol with the requested symbol."): a Want
// through the album's sheet turns its page's action row to Requested too, from what Cratarr says, never assumed. The page test
// mounts both with the server faked; here they are the real page's, in a browser. Cratarr's answers are given here (page.route;
// service workers blocked): the stand-in has no Bandcamp and no requests.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, PAGE, signIn } from './browser.mjs';
import { until } from './views.mjs';

const PAGE_URL = 'https://quay.bandcamp.com/album/tidewater';
const ID = `bc.${Buffer.from(`0|${PAGE_URL}`).toString('base64url')}`;

let d;
before(async () => (d = await device()));
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

test("a Want through the album's sheet turns its page's row to Requested, from what Cratarr says", async () => {
  const context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  const server = { asked: false, wants: 0 };
  const rows = ['Low Water', 'Slack Tide'].map((t, k) => ({ entry: `e-${k}`, file: `${t}.mp3`, id: `${ID}-${k}`, name: t, artist: 'Quay', album: 'Tidewater', duration_secs: 200, missing: false }));
  await page.route(new RegExp(`/api/albums/bandcamp/${ID}(\\?|$)`), (route) =>
    route.fulfill({ json: { source: 'bandcamp', id: ID, title: 'Tidewater', artist: 'Quay', year: 2024, genres: [], rows, record: null, release_group: null, request: server.asked ? { status: 'pending' } : null, bandcamp_credit: { state: 'none' } } }),
  );
  await page.route(new RegExp(`/api/albums/bandcamp/${ID}/open$`), (route) => route.fulfill({ json: { task: null } }));
  await page.route(/\/api\/discover(\?|$)/, (route) => route.fulfill({ json: { found: { at: 1, albums: [], notes: [] }, services: {}, lidarr: false, may_request: true, requests: {}, favourite_artists: [] } }));
  await page.route(/\/api\/requests\/want$/, (route) => {
    server.wants++;
    server.asked = true;
    return route.fulfill({ json: { request: { status: 'pending' } } });
  });
  await page.goto(`${PAGE}/#/library?view=${encodeURIComponent(`album:bandcamp/${ID}`)}`);

  const rowWant = page.locator('button.icon[aria-label="Want"]').first();
  await rowWant.waitFor({ state: 'visible', timeout: 20_000 });
  await page.getByRole('button', { name: 'Menu of Tidewater' }).first().click();
  const sheet = page.getByRole('dialog').last();
  const sheetWant = sheet.getByRole('menuitem', { name: /^Want/ }).first();
  await sheetWant.waitFor({ state: 'visible', timeout: 20_000 });
  await sheetWant.click();
  await until(() => Promise.resolve(server.wants), (n) => n === 1, 'one Want sent', 10_000);

  // Both read again once Cratarr answered: the row says Requested where it offered Want.
  await page.keyboard.press('Escape');
  await page.locator('button.icon[aria-label="Requested"]').first().waitFor({ state: 'visible', timeout: 20_000 });
  assert.equal(await page.locator('button.icon[aria-label="Want"]').count(), 0, 'the row no longer offers Want');
  await page.getByRole('button', { name: 'Menu of Tidewater' }).first().click();
  await page.getByRole('dialog').last().getByRole('menuitem', { name: /Requested/ }).first().waitFor({ state: 'visible', timeout: 20_000 });
  assert.equal(server.wants, 1, 'asked once');
  await context.close();
});
