// e2e: stand-in (it drives the stand-in through views.mjs's standin(): a real Cratarr has no switch to go out of reach)
// The globe and Home in the browser's own history (plans.md, 0.19.4's changes; the owner, 2026-12-10): the globe tapped while the
// search has words is a step, Back closing everywhere's results onto the page's own with the words kept, Forward bringing them
// again; Home leaves the search, opening as Home, and Back from it brings the words and everywhere back. Page tests imitate the
// history (tests/globe-step, tests/home-leaves-search); here it is the browser's.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, signIn } from './browser.mjs';
import { libraryFromIndex, standin, until } from './views.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

/** The search's words in every field shown, and whether everywhere's results show and the globe is on. */
const said = (page) =>
  page.evaluate(() => ({
    words: [...document.querySelectorAll('input[type=search]')].map((i) => i.value).filter(Boolean),
    everywhere: [...document.querySelectorAll('section[aria-label="Everywhere"]')].some((s) => s.getBoundingClientRect().height > 0),
    globe: document.querySelector('.page-row button.globe')?.getAttribute('aria-pressed') ?? null,
    hash: location.hash,
  }));

test("the globe is a step of the history: Back closes everywhere's results onto the page's, Forward brings them again", async () => {
  const { page } = d;
  await signIn(page, 'ann');
  // The stand-in lists no records: the library searched is what the device keeps (e2e/views, as e2e/search-scope does).
  await libraryFromIndex(page);
  await page.locator('.page-row .right button.lens').first().click({ timeout: 20_000 });
  await page.locator('.page-row input[type=search]').first().fill('noon');
  const globe = page.locator('.page-row button.globe').first();
  await globe.waitFor({ state: 'visible', timeout: 20_000 });
  await globe.click();
  await until(() => said(page), (s) => s.everywhere && s.globe === 'true', 'everywhere shown', 20_000);

  await page.goBack();
  const back = await until(() => said(page), (s) => !s.everywhere, "Back: the page's own results", 20_000);
  assert.deepEqual(back.words, ['noon'], 'the words kept');
  assert.notEqual(back.globe, 'true', "the page's own scope");
  assert.match(back.hash, /library/, 'the same page');

  await page.goForward();
  const again = await until(() => said(page), (s) => s.everywhere, 'Forward: everywhere again', 20_000);
  assert.deepEqual(again.words, ['noon']);
  assert.equal(again.globe, 'true');
});

test('Home leaves the search and opens as Home; Back brings the words and everywhere again', async () => {
  const { page } = d;
  const before = await said(page);
  assert.ok(before.everywhere && before.words[0] === 'noon', `searching everywhere, as the last test left it: ${JSON.stringify(before)}`);
  await page.getByRole('link', { name: 'Home' }).first().click();
  const home = await until(() => said(page), (s) => !/library/.test(s.hash), 'Home opened', 20_000);
  assert.deepEqual(home.words, [], 'the search left');
  assert.equal(home.everywhere, false, 'Home, not everywhere for words carried there');
  assert.equal(await page.getByRole('link', { name: 'Home' }).first().getAttribute('aria-current'), 'page', 'Home is the page shown');

  await page.goBack();
  const back = await until(() => said(page), (s) => /library/.test(s.hash) && s.words.length > 0, 'Back: the search again', 20_000);
  assert.deepEqual(back.words, ['noon']);
  assert.equal(back.everywhere, true, "with everywhere, the globe's step");
});
