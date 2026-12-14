// e2e: stand-in (it drives the stand-in through views.mjs's standin(): a real Cratarr has no switch to go out of reach)
// A sheet's head copies its item (plans.md, 0.19.4's changes; the owner, 2026-12-11: one path for every sheet): "Artist – Title"
// for a record, said by its button and put on the browser's own clipboard, which page tests can only imitate. A record's menu in
// the Library (what the device keeps, e2e/views) and a Discover card's (answered here) each copy their own.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';
import { discoverAlike, libraryFromIndex, standin, until } from './views.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

/** The sheet in front's head: its copy button, what it says it copies, and what the clipboard holds once it is tapped. */
async function headCopies(page) {
  const head = page.locator('dialog[open] button.copies, [role=dialog] button.copies').last();
  await head.waitFor({ state: 'visible', timeout: 20_000 });
  const label = await head.getAttribute('aria-label');
  const said = /^Copy “(.+)”$/.exec(label ?? '')?.[1] ?? null;
  await page.evaluate(() => navigator.clipboard.writeText(''));
  await head.click();
  const held = await until(() => page.evaluate(() => navigator.clipboard.readText()), (t) => !!t, 'the clipboard written', 10_000);
  await page.keyboard.press('Escape');
  return { said, held };
}

test("a record's sheet and a Discover card's each copy their item as \"Artist – Title\"", async () => {
  // 127.0.0.1 is a secure place: the Clipboard API is there, granted here as a person's tap grants it.
  const context = await d.browser.newContext({ viewport: { width: 1280, height: 900 }, serviceWorkers: 'block', permissions: ['clipboard-read', 'clipboard-write'] });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');

  await libraryFromIndex(page);
  await inModule(page, '/src/lib/prefs.svelte.ts', (m) => void (m.prefs.albumLayout = 'rows'));
  const menu = page.locator('li[data-subject] button[aria-label^="Menu of "]').first();
  await menu.waitFor({ state: 'visible', timeout: 20_000 });
  const title = (await menu.getAttribute('aria-label')).replace(/^Menu of /, '');
  await menu.click();
  const record = await headCopies(page);
  assert.ok(record.said?.endsWith(` – ${title}`), `"Artist – ${title}": ${record.said}`);
  assert.equal(record.held, record.said, 'what it says is what it copies');
  assert.match(await page.locator('[role=status], .toast').allInnerTexts().then((t) => t.join(' ')), /Copied/, 'and says so');

  await standin(page, 'up');
  const card = await discoverAlike(page);
  await page.goto(`${PAGE}/#/discover`);
  await page.locator(`button.open[aria-label="${card.album} by ${card.artist}"]`).first().click({ timeout: 20_000 });
  const discover = await headCopies(page);
  assert.equal(discover.said, `${card.artist} – ${card.album}`);
  assert.equal(discover.held, `${card.artist} – ${card.album}`);
  await context.close();
});
