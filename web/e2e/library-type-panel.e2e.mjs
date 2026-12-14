// e2e: stand-in (its Library is its own, one Classical record answered by context.route; a real Cratarr answers the rest with its own)
// The Library's type kept as a panel closes (0.19-review.1; the owner, 2026-12-04: on Classical with a panel open, closing it put the
// Library back on Records). A type picked is a step of the history (lib/listFilter filterStep); picked while a panel is open, that
// step is taken over the panel's own (lib/panel's guard), and the panel closing took its step back, the pick's with it. Each way
// a panel closes keeps the type: its ✕, its Back where it is the panel's first level, the browser's Back. The Library's one record
// is the test's, a Classical one (context.route; service workers blocked); its type is asked as a tap on the picker (lib/RecordsPicker's
// onchoose).
import assert from 'node:assert/strict';
import { after, afterEach, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const ID = 'al-9001';
const RECORD = { id: ID, title: 'Late Train OST', artist: 'Various Artists', year: 2005, added: null, path: null, tracks: 1, format: 'MP3', bitrate_kbps: 320, tags: [] };
const ROWS = [{ entry: 'e-0', file: 'Noon.mp3', id: 'tr-900', name: 'Noon', artist: 'Orbit Lane', album: RECORD.title, duration_secs: 200, missing: false, album_id: ID }];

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
  // The Library's filter: its one record is Classical (the server says which records pass; no composers listed, so the records show).
  await context.route(/\/api\/filter(\?|$)/, async (route) => {
    const body = route.request().postDataJSON?.() ?? null;
    if (body?.list?.kind !== 'library') return route.continue();
    const axes = [{ key: 'type', label: 'Type', kind: 'values', values: ['Classical'], counts: [1], known: 1 }];
    await route.fulfill({ json: { source: 'cratarr', items: 'albums', keys: [ID], passed: 1, total: 1, axes, reasons: [], all_back: 0 } });
  });
  await context.route(new RegExp(`/api/albums/cratarr/${ID}(\\?|$)`), (route) =>
    route.fulfill({ json: { source: 'cratarr', id: ID, title: RECORD.title, artist: RECORD.artist, year: 2005, genres: [], format: 'MP3', bitrate_kbps: 320, rows: ROWS } }),
  );
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await context?.close();
  await d.browser.close();
});

// Each test leaves the Library on Records, saved: the account's prefs, which the next page reads, are shared by the tests.
afterEach(async () => {
  await inModule(page, '/src/lib/recordTypes.svelte.ts', (m) => m.chooseType(m.ALL, false));
  await page.waitForTimeout(1500);
});

/** The Library afresh on Records, its record's panel closed: a page of its own, so no test's history is another's. */
async function library() {
  await page.close();
  page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await page.goto(`${PAGE}/#/library`);
  await inModule(page, '/src/lib/recordTypes.svelte.ts', (m) => m.chooseType(m.ALL, false));
  await page.locator('li[data-subject] button[aria-label^="View "]').first().waitFor({ state: 'visible', timeout: 20_000 });
}
const pick = async (type) => {
  await inModule(page, '/src/lib/recordTypes.svelte.ts', (m, t) => m.typeGestured(t, 'tap'), type);
  await page.waitForTimeout(500);
};
const openRecord = async () => {
  await page.locator('li[data-subject] button[aria-label^="View "]').first().waitFor({ state: 'visible', timeout: 20_000 });
  await page.evaluate(() => document.querySelector('li[data-subject] button[aria-label^="View "]').click());
  await page.waitForFunction(() => /view=/.test(location.hash), null, { timeout: 10_000 });
  await page.waitForTimeout(500);
};
/** The Library's type, the address, and whether a panel shows. */
const now = async () => ({
  type: await inModule(page, '/src/lib/recordTypes.svelte.ts', (m) => m.typeNow()),
  hash: await page.evaluate(() => location.hash),
  panel: await inModule(page, '/src/lib/panel.svelte.ts', (m) => m.panel.viewed),
});
const closed = async (how) => {
  await page.waitForFunction(() => !/view=/.test(location.hash), null, { timeout: 10_000 }).catch(() => {});
  await page.waitForTimeout(800);
  assert.deepEqual(await now(), { type: 'Classical', hash: '#/library', panel: null }, `${how}: the panel closed, the Library still on Classical`);
};
const CLOSES = {
  "its ✕": () => page.locator('button[title="Close"]').first().click(),
  "its Back, at its first level": () => inModule(page, '/src/lib/panel.svelte.ts', (m) => m.backOne()),
  "the browser's Back": () => page.goBack(),
};

for (const [how, close] of Object.entries(CLOSES)) {
  test(`Classical picked, then a record's panel: ${how} keeps Classical`, async () => {
    await library();
    await pick('Classical');
    await openRecord();
    await close();
    await closed(how);
  });
}

for (const [how, close] of Object.entries(CLOSES).filter(([h]) => h !== "the browser's Back")) {
  test(`a record's panel open, then Classical picked: ${how} keeps Classical`, async () => {
    await library();
    await openRecord();
    await pick('Classical');
    assert.deepEqual(await now(), { type: 'Classical', hash: `#/library?view=album%3Acratarr%2F${ID}`, panel: `album:cratarr/${ID}` }, 'picked, the panel still open');
    await close();
    await closed(how);
  });
}

test("a record's panel open, then Classical picked: the browser's Back takes the pick back, the panel still open", async () => {
  await library();
  await openRecord();
  await pick('Classical');
  // At once: a Back right after a pick, the account's copy of the pick still on its way (lib/accountPrefs), takes it back too.
  await page.goBack();
  await page.waitForTimeout(800);
  const n = await now();
  assert.equal(n.type, "all", `Back: Records again, as before the pick (${JSON.stringify(n)})`);
  assert.equal(n.panel, `album:cratarr/${ID}`, 'the panel as it was');
});
