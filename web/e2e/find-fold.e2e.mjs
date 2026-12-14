// Find more music folded into global search (plans.md, 0.19's changes): Beyond, MusicBrainz's and Discogs' answer, is global
// search's own. Its heading opens it in place, its artists and all its records, more as it scrolls; with nothing in Cratarr it
// shows at once under that line, no button to another page; the Find page and its address are gone (tests/addresses). The
// stand-in has no records and no Beyond, so Cratarr's answers are the test's (page.route; service workers blocked).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

/** Beyond's answer for any words: 60 records found (20 a page), two artists, one of them in the library. */
const ALBUMS = Array.from({ length: 60 }, (_, k) => ({
  title: `Far Record ${k + 1}`,
  artist: 'Orbit Lane',
  year: 1990 + (k % 30),
  cover: null,
  release_group: `rg-${k + 1}`,
  sources: k % 3 ? ['musicbrainz'] : ['musicbrainz', 'discogs'],
  type: 'Album',
  have: false,
}));
const ARTISTS = [
  { mbid: 'mb-orbit', name: 'Orbit Lane', disambiguation: 'UK duo', artist: null, have: true },
  { mbid: 'mb-orbit-2', name: 'Orbit Lane', disambiguation: 'US band', artist: null, have: false },
];
/** Cratarr's own search: "orbit" finds one record in the library; anything else, nothing. */
const HAD = { kind: 'album', subject: 'album:cratarr/al-9001', title: 'Late Train OST', artist: 'Orbit Lane', score: 1, matched: [] };

let d;
let context;
let page;
/** Beyond's pages asked: their offsets. */
const asked = [];
before(async () => {
  d = await device();
  context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block' });
  page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await page.route(/\/api\/search\/beyond(\?|$)/, (route) => {
    const u = new URL(route.request().url());
    const offset = Number(u.searchParams.get('offset') ?? 0);
    const limit = Number(u.searchParams.get('limit') ?? 20);
    asked.push(offset);
    return route.fulfill({ json: { albums: ALBUMS.slice(offset, offset + limit), artists: offset ? [] : ARTISTS } });
  });
  await page.route(/\/api\/search\?/, (route) => {
    const q = new URL(route.request().url()).searchParams.get('q') ?? '';
    const hit = /orbit/i.test(q);
    return route.fulfill({ json: { q, groups: hit ? { album: { total: 1, items: [HAD] } } : {}, top: hit ? [HAD] : [] } });
  });
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await context?.close();
  await d.browser.close();
});

/** Home's search with these words (Home's is global search). */
async function searchHome(words) {
  await page.goto(`${PAGE}/#/home`);
  await inModule(page, '/src/lib/pageView.svelte.ts', (m, w) => void (m.pageView.query = w), words);
}
/** Beyond's section as it shows: its rows' titles, the artists among them, its heading's words, whether its heading still opens more. */
const beyond = () =>
  page.evaluate(() => {
    const heads = [...document.querySelectorAll('section.global h2')];
    const head = heads.find((h) => /^Beyond\b/.test(h.textContent ?? ''));
    const section = head?.closest('section.global');
    const rows = section ? [...section.querySelectorAll('[data-beyond] li, li[data-beyond]')].map((li) => (li.textContent ?? '').replace(/\s+/g, ' ').trim()) : [];
    return { head: head?.textContent?.trim() ?? null, opens: !!head?.closest('button'), rows, hash: location.hash, find: [...document.querySelectorAll('button')].some((b) => /Find more music/.test(b.textContent ?? '')) };
  });

test("Beyond's heading opens it in place: its artists and its records, more as it scrolls, never another page", async () => {
  await searchHome('orbit lane');
  await page.locator('section.global button.head', { hasText: 'Beyond' }).waitFor({ state: 'visible', timeout: 20_000 });
  const first = await beyond();
  assert.ok(first.opens, `Beyond's heading opens it (${JSON.stringify(first)})`);
  await page.locator('section.global button.head', { hasText: 'Beyond' }).click();
  await page.waitForTimeout(800);
  const open = await beyond();
  assert.equal(open.hash.split('?')[0], '#/home', 'still Home: no Find page');
  assert.ok(open.rows.filter((r) => r.startsWith('Far Record')).length >= 20, `all of Beyond's first page (${open.rows.length} rows)`);
  assert.ok(open.rows.some((r) => /Orbit Lane.*UK duo.*in your library/.test(r)), `its artists, the library's marked (${JSON.stringify(open.rows.slice(0, 3))})`);
  assert.ok(!open.opens, 'its heading open: no › to open it again');
  // Its end in sight: the next page asked and shown.
  await page.locator('[data-beyond] li').last().scrollIntoViewIfNeeded();
  await page.waitForTimeout(1500);
  const more = await beyond();
  assert.ok(asked.includes(20), `the next page asked (offsets ${JSON.stringify(asked)})`);
  assert.ok(more.rows.filter((r) => r.startsWith('Far Record')).length >= 40, `the next page shown (${more.rows.length} rows)`);
  assert.ok(await page.getByText('Data from Discogs').first().isVisible(), "Discogs' attribution with its records");
});

test('nothing in Cratarr: Beyond shows at once under that line, no button to another page', async () => {
  await searchHome('kite theory');
  await page.getByText('Nothing in Cratarr for “kite theory”.').waitFor({ state: 'visible', timeout: 20_000 });
  await page.waitForTimeout(1500);
  const shown = await beyond();
  assert.equal(shown.find, false, 'no Find more music button');
  assert.ok(shown.rows.filter((r) => r.startsWith('Far Record')).length >= 20, `Beyond's records under it (${JSON.stringify(shown)})`);
  assert.equal(shown.hash.split('?')[0], '#/home');
});
