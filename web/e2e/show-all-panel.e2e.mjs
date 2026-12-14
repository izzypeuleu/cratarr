// Global search's Show all kept as a panel closes (the Library's type's rule, e2e/library-type-panel): Show all is a step of the
// history (lib/globalSearch showAll); taken while a panel is open it is over the panel's own step (lib/panel's guard), and the panel
// closing must close on it, not step back over it (which took Show all back, and left the panel's view in the address). Cratarr's
// answers are the test's (context.route; service workers blocked): a record, and a search finding it.
import assert from 'node:assert/strict';
import { after, afterEach, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const ID = 'al-9001';
const RECORD = { id: ID, title: 'Late Train OST', artist: 'Orbit Lane', year: 2005, added: null, path: null, tracks: 1, format: 'MP3', bitrate_kbps: 320, tags: [] };
const ROWS = [{ entry: 'e-0', file: 'Noon.mp3', id: 'tr-900', name: 'Noon', artist: 'Orbit Lane', album: RECORD.title, duration_secs: 200, missing: false, album_id: ID }];
const HIT = { kind: 'album', subject: `album:cratarr/${ID}`, title: RECORD.title, artist: RECORD.artist, score: 1, matched: [] };

let d;
let context;
let page;
before(async () => {
  d = await device();
  context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block' });
  page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await context.route(/\/api\/albums(\?|$)/, (route) =>
    route.fulfill({ json: { whose: 'ann', albums: [], sources: [{ id: 'cratarr', label: 'Cratarr', supported: true, albums: [RECORD], error: null, as_of: 1, library_info: [] }], trash_days: 14, music: null } }),
  );
  await context.route(new RegExp(`/api/albums/cratarr/${ID}(\\?|$)`), (route) =>
    route.fulfill({ json: { source: 'cratarr', id: ID, title: RECORD.title, artist: RECORD.artist, year: 2005, genres: [], format: 'MP3', bitrate_kbps: 320, rows: ROWS } }),
  );
  await context.route(/\/api\/search\?/, (route) => {
    const q = new URL(route.request().url()).searchParams.get('q') ?? '';
    return route.fulfill({ json: { q, groups: { album: { total: 1, items: [HIT] } }, top: [HIT] } });
  });
  await context.route(/\/api\/search\/beyond(\?|$)/, (route) => route.fulfill({ json: { albums: [], artists: [] } }));
});
afterEach(async () => {
  await inModule(page, '/src/lib/pageView.svelte.ts', (m) => void (m.pageView.query = ''));
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await context?.close();
  await d.browser.close();
});

/** Home, its record's panel open beside it, global search's words found, and its records' group opened whole (Show all). */
async function shownAllOverPanel() {
  await page.close();
  page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await page.goto(`${PAGE}/#/home`);
  await page.locator('section, main').first().waitFor({ state: 'visible', timeout: 20_000 });
  await inModule(page, '/src/lib/panel.svelte.ts', (m, s) => m.viewOver(s), `album:cratarr/${ID}`);
  await page.waitForFunction(() => /view=/.test(location.hash), null, { timeout: 10_000 });
  await page.waitForTimeout(800);
  await inModule(page, '/src/lib/pageView.svelte.ts', (m) => void (m.pageView.query = 'orbit'));
  await page.locator('section.global button.head').first().waitFor({ state: 'visible', timeout: 20_000 });
  await inModule(page, '/src/lib/globalSearch.svelte.ts', (m) => m.showAll('album'));
  await page.waitForTimeout(800);
  assert.equal(await all(), 'album', 'shown all, the panel still open');
}
const all = () => inModule(page, '/src/lib/globalSearch.svelte.ts', (m) => m.globalSearch.all);
const now = async () => ({ all: await all(), hash: (await page.evaluate(() => location.hash)).split('?')[0], view: await page.evaluate(() => /view=/.test(location.hash)), panel: await inModule(page, '/src/lib/panel.svelte.ts', (m) => m.panel.viewed) });

for (const [how, close] of Object.entries({
  "its ✕": () => page.locator('button[title="Close"]').first().click(),
  "its Back, at its first level": () => inModule(page, '/src/lib/panel.svelte.ts', (m) => m.backOne()),
})) {
  test(`a record's panel open, then Show all: ${how} keeps Show all`, async () => {
    await shownAllOverPanel();
    await close();
    await page.waitForTimeout(1200);
    assert.deepEqual(await now(), { all: 'album', hash: '#/home', view: false, panel: null }, `${how}: the panel closed, Show all kept`);
  });
}
