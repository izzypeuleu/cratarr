// A Bandcamp album's artist chip (SCENARIOS-BCA BCA.5, BCA.6, BCA.8; the owner, 2026-12-11, by question): the view sends its open
// beside its GET; a shared name's chip offers its candidates, the one picked kept for every account, then opened by their
// MusicBrainz id; a found artist's chip opens them at once; one being looked up is unable, saying so. Cratarr's answers are given
// here (page.route; service workers blocked, so the page's asks reach them): the stand-in has no Bandcamp.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, PAGE, signIn } from './browser.mjs';

const PAGE_URL = 'https://quay.bandcamp.com/album/tidewater';
const ID = `bc.${Buffer.from(`0|${PAGE_URL}`).toString('base64url')}`;
const DUTCH = '00000000-0000-4000-8000-000000000611';
const IRISH = '00000000-0000-4000-8000-000000000612';
const candidate = (mbid, disambiguation) => ({ mbid, name: 'Quay', disambiguation, kind: 'Group', country: null, years: null });

let d;
before(async () => (d = await device()));
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

/** The view of the album, its credit as given; what the page sent, by path. */
async function bandcampView(credit) {
  const context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  const sent = [];
  const rows = ['Low Water', 'Slack Tide'].map((t, k) => ({ entry: `e-${k}`, file: `${t}.mp3`, id: `${ID}-${k}`, name: t, artist: 'Quay', album: 'Tidewater', duration_secs: 200, missing: false }));
  await page.route(new RegExp(`/api/albums/bandcamp/${ID}(\\?|$)`), (route) =>
    route.fulfill({ json: { source: 'bandcamp', id: ID, title: 'Tidewater', artist: 'Quay', year: 2024, genres: [], rows, bandcamp_credit: credit } }),
  );
  await page.route(new RegExp(`/api/albums/bandcamp/${ID}/(open|credit)$`), (route) => {
    const r = route.request();
    sent.push({ path: new URL(r.url()).pathname.split('/').pop(), body: r.postDataJSON() });
    return route.fulfill(r.url().endsWith('/open') ? { json: { task: null } } : { status: 204 });
  });
  await page.route(/\/api\/artists\/open$/, (route) => {
    sent.push({ path: 'artists/open', body: route.request().postDataJSON() });
    return route.fulfill({ json: { artist: 'ar-77', task: null } });
  });
  await page.route(/\/api\/artists\/cratarr\?/, (route) => route.fulfill({ json: { source: 'cratarr', name: 'Quay', albums: [], appears_on: [], rows: [], favorite: false } }));
  await page.goto(`${PAGE}/#/library?view=${encodeURIComponent(`album:bandcamp/${ID}`)}`);
  const chip = page.locator('.by button.chip', { hasText: 'Quay' }).first();
  await chip.waitFor({ state: 'visible', timeout: 20_000 });
  return { page, chip, sent, context };
}

const until = async (ok, what, ms = 10_000) => {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((r) => setTimeout(r, 100))) if (ok()) return;
  assert.fail(`never: ${what}`);
};

test("a shared name: the chip's sheet offers its candidates; the one picked is kept, then opened by their id", async () => {
  const { page, chip, sent, context } = await bandcampView({ state: 'candidates', name: 'Quay', candidates: [candidate(DUTCH, 'Dutch band'), candidate(IRISH, 'Irish folk duo')] });
  await until(() => sent.some((s) => s.path === 'open'), 'the view sent its open');
  assert.deepEqual(sent.find((s) => s.path === 'open').body, { artists: [] }, 'opened by its address: nothing handed on');
  assert.equal(await chip.isEnabled(), true);
  await chip.click();
  const irish = page.getByRole('menuitem', { name: /Quay · Irish folk duo/ });
  await irish.waitFor({ state: 'visible', timeout: 10_000 });
  assert.equal(await page.getByRole('menuitem', { name: /Quay · Dutch band/ }).count(), 1, 'both offered');
  await irish.click();
  await until(() => sent.some((s) => s.path === 'artists/open'), 'the one picked opened');
  const order = sent.map((s) => s.path).filter((p) => p !== 'open');
  assert.deepEqual(order, ['credit', 'artists/open'], 'kept first, then opened');
  assert.deepEqual(sent.find((s) => s.path === 'credit').body, { mbid: IRISH });
  assert.deepEqual(sent.find((s) => s.path === 'artists/open').body, { mbid: IRISH, name: 'Quay' });
  await context.close();
});

test('a found artist: the chip opens them by their MusicBrainz id; one being looked up is unable, saying so', async () => {
  const found = await bandcampView({ state: 'found', mbid: DUTCH, name: 'Quay', how: 'bandcamp_link' });
  await found.chip.click();
  await until(() => found.sent.some((s) => s.path === 'artists/open'), 'the artist opened');
  assert.deepEqual(found.sent.find((s) => s.path === 'artists/open').body, { mbid: DUTCH, name: 'Quay' });
  assert.equal(found.sent.some((s) => s.path === 'credit'), false, 'nothing picked');
  await found.context.close();
  const asking = await bandcampView({ state: 'asking' });
  assert.equal(await asking.chip.isEnabled(), false);
  assert.equal(await asking.chip.getAttribute('title'), 'Looking it up…');
  await asking.context.close();
});
