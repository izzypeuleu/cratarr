// A record card placed by hand (APP-2, its 0.18.12 cut; the owner, 2026-12-03 and 2026-12-07): the View sheet at the account's
// Advanced (settings_advanced, the one switch), its card editor (a live card whose places, beside the title, after the artist,
// lines of their own and the cover, hold the chips, over the tray of hidden ones), each layout's own card with Reset to default,
// and the Library's cards drawn from it. The rules themselves are tests/card-layout-01812's; this is the page around them. The
// stand-in lists no records, so the Library's one is Cratarr's answer here (e2e/views: Late Train OST, three tracks), with
// Cratarr in reach: out of reach a record the device only knows of shows no play button at all, whatever its card says.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';
import { recordFoundByTrack } from './views.mjs';

const PREFS = '/src/lib/prefs.svelte.ts';
const { CHIP_NAMES } = await import('../src/lib/cardLayout.ts');
/** A chip by its name in the editor (each pill's title). */
const ID_OF = Object.fromEntries(Object.entries(CHIP_NAMES).map(([id, name]) => [name, id]));
let d;
let context;
before(async () => {
  d = await device();
  // No service worker: the page's asks reach the stubs (a worker's own fetches pass page.route by).
  context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  d.page = page;
  await signIn(page, 'ann');
  await recordFoundByTrack(page);
  await inModule(page, PREFS, (m) => void ((m.prefs.albumLayout = 'rows'), (m.prefs.albumCards = {})));
  await page.goto(`${PAGE}/#/library`);
  await page.locator('li[data-subject] button[aria-label^="View "]').first().waitFor({ state: 'visible', timeout: 20_000 });
  // Today's card, asserted first: the row says its track count and has its play button, or the test below proves nothing.
  const today = await rowsNow(page);
  assert.deepEqual([today.n, today.tracks, today.play], [1, 1, 1], `today's card: the record's track count and its play button (${JSON.stringify(today)})`);
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await context?.close();
  await d.browser.close();
});

/** The Library's rows now: how many, how many say their track count, how many have their play button. */
const rowsNow = (page) =>
  page.evaluate(() => {
    const li = [...document.querySelectorAll('li[data-subject]')].filter((e) => e.getBoundingClientRect().height > 0);
    return { n: li.length, tracks: li.filter((e) => /\b\d+ tracks?/.test(e.textContent ?? '')).length, play: li.filter((e) => e.querySelector('button[aria-label^="Play "]')).length };
  });

const openView = async (page) => {
  await page.locator('.page-row .right .pill button[aria-label="View"]').first().click({ timeout: 20_000 });
  await page.getByRole('dialog', { name: 'View' }).waitFor({ timeout: 10_000 });
};
const closeSheet = (page) => page.keyboard.press('Escape');
const EDITOR = `[role="group"][aria-label="The row's card"]`;
/** The editor's chips where they stand, by their names: beside the title, after the artist, its lines, the cover's zones (#9: each
 * by its place, `data-at`), the tray. */
const editor = async (page) => {
  const named = await page.evaluate((sel) => {
    const root = document.querySelector(sel);
    if (!root) return null;
    const chips = (label) => [...root.querySelectorAll(`.zone[aria-label="${label}"] .pill`)].map((e) => e.getAttribute('title'));
    const lines = [...root.querySelectorAll('.zone[aria-label^="Line "]')].map((z) => [...z.querySelectorAll('.pill')].map((e) => e.getAttribute('title')));
    const cover = [...root.querySelectorAll('[aria-label="On the cover"] .zone[data-at]')].flatMap((z) => {
      const pill = z.querySelector('.pill');
      return pill ? [[z.getAttribute('data-at'), pill.getAttribute('title')]] : [];
    });
    return { title: chips('Beside the title'), artist: chips('After the artist'), lines, cover, tray: chips('Hidden') };
  }, EDITOR);
  if (!named) return null;
  const ids = (ns) => ns.map((n) => ID_OF[n] ?? n);
  return { title: ids(named.title), artist: ids(named.artist), lines: named.lines.map(ids), cover: Object.fromEntries(named.cover.map(([at, n]) => [at, ID_OF[n] ?? n])), tray: ids(named.tray) };
};

test("the View sheet: at the account's Basic, no editor; at Advanced, the card editor with the card and its tray", async () => {
  const { page } = d;
  await inModule(page, PREFS, (m) => void (m.prefs.settingsAdvanced = false));
  await openView(page);
  assert.equal(await editor(page), null, 'Basic: no editor');
  await closeSheet(page);
  await inModule(page, PREFS, (m) => void (m.prefs.settingsAdvanced = true));
  await openView(page);
  assert.deepEqual(await editor(page), {
    title: ['dots', 'year'],
    artist: ['playing'],
    lines: [['tracks', 'quality', 'added', 'genres']],
    cover: { upperRight: 'play' },
    tray: ['heart', 'length', 'type', 'plays', 'lastPlayed', 'rating'],
  });
  await closeSheet(page);
});

test("the Library's rows are drawn from the card; its Reset brings today's card back", async () => {
  const { page } = d;
  await inModule(page, PREFS, (m) => void (m.prefs.albumCards = { rows: { title: ['year'], artist: [], lines: [], cover: [] } }));
  await page.waitForTimeout(500);
  const rows = () => rowsNow(page);
  const placed = await rows();
  assert.ok(placed.n > 0, 'records listed');
  assert.deepEqual([placed.tracks, placed.play], [0, 0], `the year alone: no track count, no play button (${JSON.stringify(placed)})`);
  await inModule(page, PREFS, (m) => void (m.prefs.settingsAdvanced = true));
  await openView(page);
  await page.locator(`${EDITOR} button`, { hasText: 'Reset to default' }).first().click();
  await closeSheet(page);
  await page.waitForTimeout(500);
  const back = await rows();
  assert.deepEqual([back.tracks, back.play], [back.n, back.n], `today's card again: each row its track count and its play button (${JSON.stringify(back)})`);
  assert.equal(await inModule(page, PREFS, (m) => m.prefs.albumCards.rows ?? null), null, 'its kept card gone: the default');
});
