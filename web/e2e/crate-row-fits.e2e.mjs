// A crate's record row whose artist line runs long fits its pane (0.19.8, the owner's "Music For" crate: "Music For 陰陽師", its
// artists one long line, widened the results past the pane, which shifted left and clipped). The line ends in an ellipsis.
// The stand-in has no records: the crate's preview is the test's (page.route; service workers blocked).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, PAGE, signIn } from './browser.mjs';

const ARTISTS = Array.from({ length: 12 }, (_, i) => `夢枕獏${i} 伶楽舍${i}`).join(', ') + ', Brian Eno with J. Peter Schwalm';
const row = (i, album, artist) => ({
  entry: `e${album}${i}`, file: `${album}/${i}.flac`, id: `t-${album}-${i}`, name: `Track ${i}`, artist, album, album_artist: artist,
  album_id: `al-${album.length}`, album_tracks: 21, duration_secs: 200, missing: false,
});
const ROWS = [...Array.from({ length: 3 }, (_, i) => row(i + 1, 'Music For 陰陽師', ARTISTS)), row(1, 'Music For 18 Limiters', 'Short Name')];

let d;
before(async () => (d = await device()));
after(() => d.browser.close());

/** The crate's list in sight, how wide it runs against the pane that holds it (the first of its holders that scrolls or clips),
 *  and whether each long line is cut with an ellipsis. */
const measure = (page, list) =>
  page.evaluate((sel) => {
    const box = (e) => e.getBoundingClientRect().toJSON();
    const el = document.querySelector(sel);
    let pane = el.parentElement;
    while (pane && pane !== document.body && getComputedStyle(pane).overflowX === 'visible') pane = pane.parentElement;
    const subs = [...el.querySelectorAll('.sub')].filter((s) => s.textContent.length > 100);
    return {
      pane: { right: box(pane).right, scrollWidth: pane.scrollWidth, clientWidth: pane.clientWidth },
      rights: [...el.querySelectorAll(':scope > *')].map((r) => Math.round(box(r).right)),
      cut: subs.map((s) => s.scrollWidth > s.clientWidth && getComputedStyle(s).textOverflow === 'ellipsis'),
    };
  }, list);

test("a crate's rows with a long artist line keep its pane their own width, the line cut with an ellipsis", async () => {
  const context = await d.browser.newContext({ viewport: { width: 1600, height: 1000 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.route(/\/api\/crates\/preview(\?|$)/, (r) => r.fulfill({ json: { source: 'cratarr', total: ROWS.length, rows: ROWS, reasons: [], all_back: 0 } }));
  await signIn(page, 'ann');
  await page.goto(`${PAGE}/#/library?view=crate-new`);
  await page.reload();
  const words = page.getByLabel('Words for a crate');
  await words.waitFor({ timeout: 15_000 });
  await words.fill('records starting with Music For');
  await words.press('Enter');

  for (const view of ['Records', 'Tracks']) {
    await page.getByRole('group', { name: 'Show the crate as' }).getByText(view, { exact: true }).click();
    const list = view === 'Records' ? 'ol.preview' : 'ol.rows[aria-label="The crate\'s tracks"]';
    await page.locator(`${list} > li`).first().waitFor({ timeout: 15_000 });
    await page.waitForTimeout(400);
    const m = await measure(page, list);
    assert.ok(m.pane.scrollWidth <= m.pane.clientWidth, `${view}: the pane scrolls no wider than it is (${m.pane.scrollWidth} of ${m.pane.clientWidth})`);
    assert.ok(m.rights.every((r) => r <= m.pane.right + 1), `${view}: each row ends inside the pane (${m.rights} of ${Math.round(m.pane.right)})`);
    assert.ok(m.cut.length && m.cut.every(Boolean), `${view}: the long line cut with an ellipsis (${m.cut})`);
  }
  assert.deepEqual(errors.filter((e) => !/Not here/.test(e)), [], 'the page threw nothing');
  await context.close();
});
