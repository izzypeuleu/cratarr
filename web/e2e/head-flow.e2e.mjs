// A header's chips flow around its profile (the owner, by question: "Flow around"): on a wide panel the profile stands at the
// header's right and what the header says runs beside it, the lines short there, then below it the whole width, again on a
// fold or a resize. Red first: the header was two columns, so its chips wrapped in the narrow one all the way down.
// Under 800 px of window the record is over the page, its header that wide. The stand-in has no records, so the record and
// its profile are the test's (page.route; service workers blocked).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const ID = 'al-flow';
/** Many words of two kinds: more than fit beside the profile. */
const kind = (k, n) => ({ kind: k, hand: false, words: Array.from({ length: n }, (_, i) => ({ word: `${k} word ${i + 1}`, sources: ['musicbrainz'] })) });
const RECORD = {
  source: 'cratarr', id: ID, title: 'Long Shoreline', artist: 'Glass Harbour', year: 2020, genres: [], format: 'FLAC', bitrate_kbps: 900, rows: [],
  words: { kinds: [kind('genre', 40), kind('style', 40)], tracks: [] },
};
const number = (key, lo, hi) => ({ key, lo, hi, bins: [1, 3, 5, 3, 1], q1: lo + (hi - lo) / 4, mid: (lo + hi) / 2, q3: lo + ((hi - lo) * 3) / 4 });
const PROFILE = {
  tracks: 10, heard: 10, styles: [], artists: [],
  numbers: [number('tempo', 80, 140), number('energy', 0.2, 0.8), number('danceability', 0.3, 0.9), number('year', 1990, 2020)],
  moods: [{ name: 'calm', lift: 1.4 }, { name: 'dark', lift: 1.2 }],
};

let d;
before(async () => (d = await device()));
after(() => d.browser.close());

/** Each chip's box and the profile's, in the header. */
const boxes = (page) =>
  page.evaluate(() => {
    const box = (e) => e.getBoundingClientRect().toJSON();
    const head = document.querySelector('header.meta');
    return { profile: box(head.querySelector('.head-spread .profile')), chips: [...head.querySelectorAll('p.words button')].map(box) };
  });

test('a wide header: the chips run beside the profile, short there, and below it the whole width', async () => {
  const context = await d.browser.newContext({ viewport: { width: 790, height: 900 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.route(new RegExp(`/api/albums/cratarr/${ID}(\\?|$)`), (r) => r.fulfill({ json: RECORD }));
  await page.route(/\/api\/filter(\?|$)/, (r) =>
    r.fulfill({ json: { source: 'cratarr', items: { kind: 'tracks', ids: [] }, keys: [], passed: 0, total: 0, axes: [], tempo: { bands: [] }, profile: PROFILE, reasons: [], all_back: 0 } }),
  );
  await signIn(page, 'ann');
  await page.goto(`${PAGE}/#/library?view=album%3Acratarr%2F${ID}`);
  await page.reload();
  await page.locator('header.meta .head-spread .profile').waitFor({ timeout: 15_000 });
  await page.locator('header.meta p.words button').first().waitFor();

  const { profile, chips } = await boxes(page);
  const beside = chips.filter((c) => c.top < profile.bottom);
  const below = chips.filter((c) => c.top >= profile.bottom);
  assert.ok(beside.length, 'some chips beside the profile');
  assert.ok(beside.every((c) => c.right <= profile.left), 'beside it, they stop short of it');
  assert.ok(below.length, `some chips below it (${chips.length} chips, the profile ${Math.round(profile.top)}–${Math.round(profile.bottom)})`);
  assert.ok(below.some((c) => c.right > profile.left), 'below it, they run under it: the whole width');

  // Narrowed (still wide), they flow again: the lines below still run the whole width.
  await page.setViewportSize({ width: 680, height: 900 });
  await page.waitForTimeout(300);
  const narrow = await boxes(page);
  assert.ok(narrow.chips.some((c) => c.top >= narrow.profile.bottom && c.right > narrow.profile.left), 'narrowed, below it the whole width');
  assert.deepEqual(errors, [], 'the page threw nothing');
  await context.close();
});

// A short profile and few words (0.19.8, the owner's "A Hawk and a Hacksaw": its genres wrapped though there was room below the
// profile): the header's rows were one box as wide as its widest row, so a row below the profile ran no wider than one beside it.
const FEW_ID = 'al-few';
const FEW = {
  ...RECORD, id: FEW_ID, title: 'Small Hours',
  words: { kinds: [{ ...kind('genre', 6) }, { ...kind('style', 4) }], tracks: [] },
};
const SHORT = { tracks: 13, heard: 0, styles: [], artists: [], numbers: [number('year', 2002, 2002)], moods: [] };

test('a short profile: the rows below it run the whole width of the header', async () => {
  const context = await d.browser.newContext({ viewport: { width: 1920, height: 1080 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.route(new RegExp(`/api/albums/cratarr/${FEW_ID}(\\?|$)`), (r) => r.fulfill({ json: FEW }));
  await page.route(/\/api\/filter(\?|$)/, (r) =>
    r.fulfill({ json: { source: 'cratarr', items: { kind: 'tracks', ids: [] }, keys: [], passed: 0, total: 0, axes: [], tempo: { bands: [] }, profile: SHORT, reasons: [], all_back: 0 } }),
  );
  await signIn(page, 'ann');
  await page.goto(`${PAGE}/#/library?view=album%3Acratarr%2F${FEW_ID}`);
  await page.reload();
  // The record over the page, as wide as the window (the owner's: no sidebar).
  await inModule(page, '/src/lib/prefs.svelte.ts', (m) => void (m.prefs.sidebar = false));
  // The record over the page is the dialog; the panel it was in may still be on its way out, so only the dialog is read.
  const over = page.getByRole('dialog', { name: 'Playlist' });
  await over.locator('header.meta .head-spread .profile').waitFor({ timeout: 15_000 });
  await over.locator('header.meta p.words button').first().waitFor();

  const { head, profile, rows } = await over.evaluate((view) => {
    const box = (e) => e.getBoundingClientRect().toJSON();
    const meta = view.querySelector('header.meta');
    const pad = parseFloat(getComputedStyle(meta).paddingRight);
    return { head: { ...box(meta), right: box(meta).right - pad }, profile: box(meta.querySelector('.head-spread .profile')), rows: [...meta.querySelectorAll('p.words')].map(box) };
  });
  const below = rows.filter((r) => r.top >= profile.bottom);
  assert.ok(below.length, `rows below the profile (its bottom ${Math.round(profile.bottom)}, rows at ${rows.map((r) => Math.round(r.top))})`);
  for (const r of below) assert.ok(r.right >= head.right - 1, `a row below the profile ends at the header's right (${Math.round(r.right)} of ${Math.round(head.right)})`);
  assert.deepEqual(errors, [], 'the page threw nothing');
  await context.close();
});
