// e2e: stand-in (it drives the stand-in through views.mjs's standin(): a real Cratarr has no switch to go out of reach)
// One offline mode and one way of waiting (plans.md, decision 0112's point-release item): with Cratarr out of reach, what each page
// does. A report, not a test of a rule yet: it asserts nothing but that it ran, and logs per page its waits (the mark and the line
// it says), the one line it says where it can't answer (lib/Notice's away), its notices, its empty words, the rows it shows from
// the device, and any toast. Its table confirms or corrects OFFLINE-LEFT.md's reading; each gap it shows becomes a red of its own.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, PAGE, signIn } from './browser.mjs';
import { libraryFromIndex, standin } from './views.mjs';

const PAGES = ['home', 'playlists', 'library', 'discover', 'crates', 'insights', 'health', 'settings', 'requests', 'downloads'];

let d;
before(async () => (d = await device()));
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  await d.browser.close();
});

/** What the page shows now: its waits, its one lines, its notices, its empty words, its rows, its toasts. */
const shows = (page) =>
  page.evaluate(() => {
    const seen = (el) => {
      const r = el.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden';
    };
    const texts = (sel) => [...document.querySelectorAll(sel)].filter(seen).map((e) => (e.textContent ?? '').replace(/\s+/g, ' ').trim()).filter(Boolean);
    return {
      loaders: [...document.querySelectorAll('svg.loader')].filter(seen).length,
      waiting: texts('.page-loading .opening, .mark .for, .mark + span'),
      away: texts('p.away'),
      notices: texts('p.notice'),
      empty: texts('.empty, .none p'),
      rows: [...document.querySelectorAll('li[data-subject], li[data-track]')].filter(seen).length,
      toasts: texts('.toast'),
    };
  });

test('with Cratarr out of reach, what each page does (a report)', async () => {
  const { page } = d;
  await signIn(page, 'ann');
  // The device's index read in, then Cratarr gone (e2e/views).
  await libraryFromIndex(page);
  const table = {};
  for (const p of PAGES) {
    await page.goto(`${PAGE}/#/${p}`);
    // Past the loader's due time and a slow answer's: what stays is what it does offline.
    await page.waitForTimeout(5000);
    table[p] = await shows(page);
    console.log(`offline ${p}: ${JSON.stringify(table[p])}`);
  }
  // A record's panel, opened from the Library as the device keeps it.
  await page.goto(`${PAGE}/#/library`);
  await page.locator('li[data-subject] button[aria-label^="View "]').first().click({ timeout: 20_000 }).catch(() => {});
  await page.waitForTimeout(5000);
  table['a record'] = await shows(page);
  console.log(`offline a record: ${JSON.stringify(table['a record'])}`);
  // The whole table at once, a line a page.
  console.log(
    'offline table:\n' +
      Object.entries(table)
        .map(([p, s]) => `${p.padEnd(10)} rows ${String(s.rows).padStart(3)} | loaders ${s.loaders} ${s.waiting.join(' / ')} | away ${s.away.join(' / ')} | notices ${s.notices.join(' / ')} | empty ${s.empty.join(' / ')} | toasts ${s.toasts.join(' / ')}`)
        .join('\n'),
  );
  assert.equal(Object.keys(table).length, PAGES.length + 1, 'every page looked at');
  assert.deepEqual(d.errors, [], 'the page threw nothing');
});
