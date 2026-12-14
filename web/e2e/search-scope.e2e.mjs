// e2e: stand-in (it drives the stand-in through views.mjs's standin(): a real Cratarr has no switch to go out of reach)
// Search's two scopes (plans.md, 0.19's changes; the owner, 2026-12-04): global search stays global until it is left on purpose
// (the globe, the words cleared, another page), where it finds nothing too, saying so in its results' place; never the page's
// search taking over unchosen because the words were edited to nothing found.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, signIn } from './browser.mjs';
import { libraryFromIndex, standin } from './views.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

test('global search edited to nothing found stays global, and says it found nothing', async () => {
  const { page } = d;
  await signIn(page, 'ann');
  // The stand-in lists no records: the library searched is what the device keeps (e2e/views, as e2e/offline searches it).
  await libraryFromIndex(page);
  await page.locator('.page-row .right button.lens').first().click({ timeout: 20_000 });
  const field = page.locator('.page-row input[type=search]').first();
  // A track's name: found elsewhere than the Library's records, so the globe comes.
  await field.fill('noon');
  const globe = page.locator('.page-row button.globe').first();
  await globe.waitFor({ state: 'visible', timeout: 20_000 });
  await globe.click();
  await page.locator('section[aria-label="Everywhere"]').first().waitFor({ state: 'visible', timeout: 20_000 });
  await field.fill('qzxvbnwk');
  await page.waitForTimeout(2000);
  assert.equal(await globe.count(), 1, 'the globe stays while global, with nothing found');
  assert.equal(await globe.getAttribute('aria-pressed'), 'true', 'still global');
  const everywhere = page.locator('section[aria-label="Everywhere"]').first();
  assert.ok(await everywhere.isVisible(), "everywhere's results' place still shows");
  assert.match(await everywhere.innerText(), /Nothing in Cratarr/, 'and says it found nothing there');
});
