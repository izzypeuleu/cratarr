// A result found deep (plans.md, 0.19's changes; the owner, 2026-12-04: B): a record found by what it holds opens as a track found
// does (lib/reveal): whole, the search gone as every result's goes, scrolled to its first matched track and every matched one
// marked; never narrowed to the words in the page's search (decision 0072's exception: two taps on one list doing two things, a
// crate seeming to hold one track, the page's scope taken unchosen). The stand-in has no records, so Cratarr's answers are the
// test's (e2e/views: a record found by one of its tracks).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';
import { recordFoundByTrack } from './views.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

test('a record found by one of its tracks opens whole, the search gone, its matched tracks marked and the first in view', async () => {
  // No service worker: the page's asks reach the stubs (a worker's own fetches pass page.route by).
  const context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await recordFoundByTrack(page);
  await inModule(page, '/src/lib/prefs.svelte.ts', (m) => void (m.prefs.albumLayout = 'rows'));
  await page.goto(`${PAGE}/#/library`);
  await page.locator('li[data-subject] button[aria-label^="View "]').first().waitFor({ state: 'visible', timeout: 20_000 });
  await page.locator('.page-row .right button.lens').first().click({ timeout: 20_000 });
  await page.locator('.page-row input[type=search]').first().fill('noon');
  // The record found by its track: the Library narrows to it, its line saying which track.
  const view = page.locator('li[data-subject] button[aria-label^="View "]').first();
  await view.waitFor({ state: 'visible', timeout: 20_000 });
  await page.waitForTimeout(800);
  await view.click();
  await page.locator('li[data-track]').first().waitFor({ state: 'visible', timeout: 20_000 });
  await page.waitForTimeout(1500);
  const query = await inModule(page, '/src/lib/pageView.svelte.ts', (m) => m.pageView.query);
  assert.equal(query, '', 'the search gone, as every result\'s goes');
  const rows = await page.evaluate(() =>
    [...document.querySelectorAll('li[data-track]')].map((li) => {
      const r = li.getBoundingClientRect();
      return { title: (li.querySelector('.row')?.textContent ?? '').replace(/\s+/g, ' ').trim(), marked: !!li.querySelector('.row.active'), seen: r.top >= 0 && r.bottom <= innerHeight };
    }),
  );
  const hits = rows.filter((r) => /noon/i.test(r.title));
  assert.ok(hits.length > 0, `a track the words match is listed: ${JSON.stringify(rows)}`);
  assert.ok(rows.length > hits.length, `the record whole, not narrowed to the words (a track they don't match listed too): ${JSON.stringify(rows)}`);
  assert.ok(hits.every((r) => r.marked), `every matched track marked: ${JSON.stringify(hits)}`);
  assert.ok(rows.filter((r) => !/noon/i.test(r.title)).every((r) => !r.marked), 'none other marked');
  assert.ok(hits[0].seen, `the first matched track in view: ${JSON.stringify(hits[0])}`);
  await context.close();
});
