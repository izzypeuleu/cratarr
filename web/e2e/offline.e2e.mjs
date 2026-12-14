// e2e: stand-in (it drives the stand-in through its own address or reads the stand-in's own data: a real Cratarr has neither)
// Browsing with Cratarr away, in a real browser (e2e/standin.mjs): the whole library read from what the device keeps.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const PREFS = '/src/lib/prefs.svelte.ts';
const PLAYER = '/src/lib/localPlayer.svelte.ts';
const standin = (page, what) => page.evaluate((w) => fetch(`/api/standin/${w}`).then((r) => r.json()), what);

/** A track as the page lists what it keeps (lib/offline), its stream in the cache the service worker reads. */
const keepStream = (page, who, id, album) =>
  page.evaluate(
    async ({ who, id, album }) => {
      const list = `cratarr-offline-index-2@${who}`;
      const kept = JSON.parse(localStorage.getItem(list) ?? '{}');
      kept[`cratarr/${id}`] = { source: 'cratarr', id, name: id, artist: null, album: null, album_id: album, duration_secs: 1, bytes: 1, at: 1 };
      localStorage.setItem(list, JSON.stringify(kept));
      await (await caches.open('cratarr-offline-2')).put(`/api/stream/cratarr/${id}`, new Response('sound'));
    },
    { who, id, album },
  );

/** The Library's records as they show: each one's title, dimmed or not, and whether it offers Play. */
const records = (page) =>
  page.evaluate(() =>
    Object.fromEntries(
      [...document.querySelectorAll('li[data-subject]')].map((li) => {
        const title = li.querySelector('button[aria-label^="View "]').getAttribute('aria-label').slice('View '.length);
        return [title, { off: !!li.querySelector('.off'), play: !!li.querySelector('button[aria-label^="Play "]') }];
      }),
    ),
  );

/** How wide a record's cover came out in its row: none where nothing was drawn. */
const coverDrawn = (page, title) =>
  page.evaluate((title) => {
    const row = [...document.querySelectorAll('li[data-subject]')].find((li) => li.querySelector(`button[aria-label="View ${title}"]`));
    return row?.querySelector('img')?.naturalWidth ?? 0;
  }, title);

async function until(ask, ok, what, ms = 45_000) {
  const end = Date.now() + ms;
  for (;;) {
    const now = await ask().catch((e) => e);
    if (ok(now)) return now;
    if (Date.now() > end) assert.fail(`${what}: ${JSON.stringify(now)}`);
    await new Promise((go) => setTimeout(go, 250));
  }
}

let d;
before(async () => (d = await device()));
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  await d.browser.close();
  assert.deepEqual(d.errors, [], 'the page threw nothing');
});

test('a page opened with Cratarr gone and no service worker to answer throws nothing', async () => {
  const context = await d.browser.newContext({ serviceWorkers: 'block' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await signIn(page, 'ann');
  await standin(page, 'down');
  await page.goto(PAGE);
  await page.waitForTimeout(3_000);
  await standin(page, 'up');
  await context.close();
  assert.deepEqual(errors, []);
});

test('Cratarr gone, what is not here is dimmed, Available offline shows what plays, and a stream the browser dropped reads as not here', async () => {
  const page = d.page;
  await signIn(page, 'ann');
  // Where the stand-in's library stands, which index.e2e moves: the index and its covers in step.
  await until(() => inModule(page, '/src/lib/deviceSync.svelte.ts', (m) => [m.indexSync.rev, m.indexSync.covers]), ([index, covers]) => index !== null && index === covers, 'the index', 60_000);
  await keepStream(page, 'ann', 'tr-kept', 'al-10');
  await page.goto(`${PAGE}/#/library`);
  await page.reload();
  await standin(page, 'down');
  await until(() => records(page), (r) => r['Second Wind']?.off && r['First Light']?.off === false, 'the marks');
  assert.deepEqual((await records(page))['Second Wind'], { off: true, play: false });
  assert.deepEqual((await records(page))['First Light'], { off: false, play: true });
  await until(() => coverDrawn(page, 'Second Wind'), (w) => w > 0, 'the small cover of a record not here');

  const was = await inModule(page, PREFS, (m) => m.prefs.albumLayout);
  const shown = Object.keys(await records(page)).length;
  await inModule(page, PREFS, (m) => void (m.prefs.albumLayout = 'grid'));
  await until(() => page.locator('.tile.off').count(), (n) => n === shown - 1, 'the tiles: all but the one with something here');
  assert.deepEqual((await records(page))['First Light'], { off: false, play: true });
  await inModule(page, PREFS, (m, was) => void (m.prefs.albumLayout = was), was);

  await page.locator('button.funnel').first().click();
  await page.getByText('Available offline').click();
  await page.keyboard.press('Escape');
  await until(() => records(page), (r) => r['First Light'] && !r['Second Wind'], 'what plays alone');
  const said = await page.locator('[role=alert], .toast').allInnerTexts();
  assert.deepEqual(said, [], 'nothing said of what the filter could not ask');

  await page.evaluate(() => caches.open('cratarr-offline-2').then((c) => c.delete('/api/stream/cratarr/tr-kept')));
  await page.reload();
  await until(() => inModule(page, '/src/lib/offline.svelte.ts', (m) => Object.keys(m.offline.kept).length), (n) => n === 0, 'the list held to the cache');
  await inModule(page, '/src/lib/listFilter.svelte.ts', (m) => m.setSwitch('library', 'here', false));
  await until(() => records(page), (r) => r['First Light']?.off && r['Second Wind']?.off, 'a dropped stream reads as not here');
});

test('Cratarr gone, search finds the library in what the device keeps, says nothing of the rest, and an artist found opens', async () => {
  const page = d.page;
  await page.locator('button.lens').first().click();
  // A track at every rev the stand-in's library stands at.
  await page.locator('input[type=search]').fill('noon');
  await page.locator('button.globe').click({ timeout: 20_000 });
  await page.getByRole('button', { name: 'Open Noon' }).waitFor({ timeout: 20_000 });
  const everywhere = await page.locator('section[aria-label="Everywhere"]').innerText();
  assert.ok(!everywhere.includes('Cannot reach'), everywhere);
  assert.ok(!/Playlists|Crates|Genres|Requested/.test(everywhere), everywhere);

  await page.locator('input[type=search]').fill('ana bell');
  await page.getByRole('button', { name: 'Open Ana Bell' }).first().click({ timeout: 20_000 });
  // Its header's count, in its records' word (SB5.1: "2 records", "3 EPs", "1 album"), then its tracks.
  await page.getByText(/^\d+ (album|EP|single|broadcast|compilation|record)s? • \d+ tracks?/).first().waitFor({ timeout: 20_000 });
  assert.deepEqual(await page.locator('[role=alert], .toast').allInnerTexts(), [], 'nothing said of what could not be asked');
});

// The owner, testing 0.16.0: closing the full player brought back the search the record had been opened from, over the record.
test('the full player closed over a record opened from a search leaves the record: the search stays gone', async () => {
  const page = d.page;
  // A phone's width: the player is over the page there, with a step of its own in the history.
  await page.setViewportSize({ width: 412, height: 915 });
  const words = () => inModule(page, '/src/lib/pageView.svelte.ts', (m) => m.pageView.query);
  // From the Library alone: the artist the test before opened is a panel over the page at this width, with a search's results of
  // its own over the page's.
  await page.evaluate(() => (location.hash = '#/library'));
  await page.locator('[role=dialog][aria-label=Playlist]').waitFor({ state: 'detached', timeout: 20_000 });
  await page.locator('button.lens').first().click();
  await page.locator('input[type=search]').fill('first light');
  await page.locator('button.globe').click({ timeout: 20_000 });
  await page.getByRole('button', { name: 'Open First Light' }).first().click({ timeout: 20_000 });
  await until(words, (q) => q === '', 'the words gone once the record opened');
  await inModule(page, '/src/lib/live.svelte.ts', (m) => void (m.player.full = true));
  await until(() => page.evaluate(() => history.state?.player === true), (on) => on, "the player's step");
  await inModule(page, '/src/lib/live.svelte.ts', (m) => void (m.player.full = false));
  await until(() => page.evaluate(() => !history.state?.player), (off) => off, "its step gone");
  await page.waitForTimeout(1_000);
  assert.equal(await words(), '', 'the search not back over the record');
  await page.setViewportSize({ width: 1280, height: 720 });
});

test("a list's covers are asked at the size they are drawn, never whole, and a record's panel asks its own whole", async () => {
  // A browser of its own, so that every cover is asked as it comes, none from what an earlier test left; two device pixels to a
  // CSS one, as a tablet's.
  await standin(d.page, 'up');
  const context = await d.browser.newContext({ deviceScaleFactor: 2 });
  const page = await context.newPage();
  await signIn(page, 'ann');
  await until(() => inModule(page, '/src/lib/deviceSync.svelte.ts', (m) => [m.indexSync.rev, m.indexSync.covers]), ([index, covers]) => index !== null && index === covers, 'the index', 60_000);
  await standin(page, 'down');
  const asked = [];
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (/^\/api\/albums\/[^/]+\/[^/]+\/cover$/.test(u.pathname)) asked.push(u.pathname + u.search);
  });
  /** Each cover `selector` finds: the device pixels its box holds, and the size it asked. */
  const drawn = (selector) =>
    page.evaluate(
      (selector) =>
        [...document.querySelectorAll(selector)].map((img) => {
          const box = img.getBoundingClientRect();
          return { px: Math.max(box.width, box.height) * devicePixelRatio, size: Number(new URL(img.src).searchParams.get('size')) };
        }),
      selector,
    );
  /** The least size that fills it. */
  const fits = (r) => r.size >= r.px && (r.size === 160 || r.size / 2 < r.px);
  const layout = (to) => inModule(page, PREFS, (m, to) => void (m.prefs.albumLayout = to), to);

  // Rows, their covers lazy.
  await layout('rows');
  await page.goto(`${PAGE}/#/library`);
  await page.locator('li[data-subject] img').first().waitFor({ timeout: 45_000 });
  for (const r of await drawn('li[data-subject] img')) assert.ok(fits(r), JSON.stringify(r));
  // A grid's tiles, large enough that the device's pixels and CSS's ask different sizes.
  await layout('grid');
  await until(() => drawn('.tile img'), (rs) => rs.length > 0 && rs.every(fits), 'the tiles at the size they are drawn');
  // The flow draws its covers at once, not lazily: nothing whole even so.
  await layout('flow');
  await until(() => page.evaluate(() => document.querySelectorAll('.lists img').length), (n) => n > 0, 'the flow');
  await page.waitForTimeout(1_000);
  assert.ok(asked.length > 0 && asked.every((a) => a.includes('size=')), `nothing whole, not even before a box is laid out: ${JSON.stringify(asked)}`);

  // A record's panel: its own cover whole, beside the list, and alone in its flow in a short, wide window, as a phone on its side.
  await layout('rows');
  await page.getByRole('button', { name: 'View First Light' }).first().click();
  const own = () => page.evaluate(() => [...document.querySelectorAll('.hero img')].map((img) => img.getAttribute('src')));
  await until(own, (srcs) => srcs.length > 0 && srcs.every((src) => !src.includes('size=')), "the panel's own cover, whole");
  await page.setViewportSize({ width: 900, height: 500 });
  await until(() => page.evaluate(() => !!document.querySelector('.hero.flowing img')), (alone) => alone, 'its cover alone in its flow');
  await until(own, (srcs) => srcs.length > 0 && srcs.every((src) => !src.includes('size=')), "the panel's own cover in its flow, whole");
  await standin(page, 'up');
  await context.close();
});

test('the network cut, the player names the track that plays, though its cover never comes', async () => {
  // The tablet, 0.16.1 (the owner): offline, Zero played and the bar named the track before, Indiamore's, its cover and
  // length, for good. A cut network drops what it is asked: the new track's cover is asked and never answered.
  // Its own requests only, so each is the page's to answer or drop (a service worker's are not).
  const context = await d.browser.newContext({ viewport: { width: 412, height: 915 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  const jpeg = readFileSync(new URL('./cover.jpg', import.meta.url));
  await page.route(/\/api\/(cover|albums)\/cratarr\/(tr-ahead|al-zero)/, () => {});
  await page.route(/\/api\/cover\/cratarr\/tr-krishna/, (r) => r.fulfill({ body: jpeg, contentType: 'image/jpeg' }));
  await signIn(page, 'ann');
  await standin(page, 'down');
  const song = (id, name, album, album_id) => ({ entry: `e-${id}`, source: 'cratarr', id, name, artist: null, album, album_id, duration_secs: 274, addable: true });
  const queue = [song('tr-krishna', 'Little Krishna & The Girls', 'Indiamore', 'al-indiamore'), song('tr-ahead', 'Go Ahead', 'Zero', 'al-zero')];
  await inModule(page, PLAYER, (m, q) => void ((m.local.queue = q), (m.local.index = 0), (m.local.paused = true)), queue);
  const named = () => page.evaluate(() => document.querySelector('[aria-label^="Open the player: "]')?.getAttribute('aria-label').slice('Open the player: '.length) ?? null);
  await until(named, (n) => n === 'Little Krishna & The Girls', 'the first track named');
  await until(() => inModule(page, '/src/lib/remote.svelte.ts', (m) => m.shownCover()), (src) => src?.includes('tr-krishna'), 'its cover');
  // The next plays, its place told five times a second, as the app tells it.
  await inModule(page, PLAYER, (m) => {
    m.local.index = 1;
    m.local.position = 0;
    const tick = setInterval(() => (m.local.position += 0.2), 200);
    setTimeout(() => clearInterval(tick), 15_000);
  });
  await until(named, (n) => n === 'Go Ahead', 'the track that plays named', 12_000);
  await standin(page, 'up');
  await context.close();
});

// Opened with Cratarr out of reach (the app away from home): Playlists lists what the device keeps once reads move to the device,
// with no line saying they need Cratarr (one offline mode: every page answers from the device where it can). Reads move on the
// second look, LOOK_AGAIN_MS after the first failure; the list follows them then, not at the shell's next poll.
test('opened with Cratarr gone, Playlists lists the playlists the device keeps as soon as reads move to it', async () => {
  // A context of its own: signed in afresh, whatever the tests before it left.
  const context = await d.browser.newContext();
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await until(() => inModule(page, '/src/lib/deviceSync.svelte.ts', (m) => [m.indexSync.rev, m.indexSync.covers]), ([index, covers]) => index !== null && index === covers, 'the index', 60_000);
  const kept = await inModule(page, '/src/lib/deviceAnswers.svelte.ts', (m) => m.devicePlaylists().then((r) => (r ?? []).map((p) => p.name)));
  assert.ok(kept.length > 0, 'the device keeps a playlist, or this proves nothing');
  await standin(page, 'down');
  try {
    await page.goto(`${PAGE}/#/playlists`);
    await page.reload();
    await until(() => inModule(page, '/src/lib/deviceIndex.svelte.ts', (m) => m.readsNow().from), (f) => f === 'device', 'reads on the device', 20_000);
    const shown = () =>
      page.evaluate(() => ({ away: [...document.querySelectorAll('main p.away')].map((p) => p.textContent.trim()), text: document.querySelector('main')?.textContent ?? '' }));
    // Three seconds after reads moved: well under the shell's poll away (30 s).
    const end = Date.now() + 3_000;
    let now = await shown();
    while (Date.now() < end && !(now.away.length === 0 && kept.every((n) => now.text.includes(n)))) {
      await new Promise((go) => setTimeout(go, 250));
      now = await shown();
    }
    assert.deepEqual(now.away, [], 'no line saying the playlists need Cratarr');
    assert.deepEqual(kept.filter((n) => !now.text.includes(n)), [], "the device's playlists listed");
  } finally {
    await standin(page, 'up');
    await context.close();
  }
});
