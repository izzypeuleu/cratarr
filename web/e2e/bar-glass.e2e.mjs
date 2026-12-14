// The top bar's glass, one rule on every page (plans.md, 0.19's changes; decided 2026-12-04): on the right one glass, the
// pill, every page's buttons in its slots in one order (search; Filter and View; the page's own, Select and Reset among
// them; the mode, Basic or Advanced; the page's action last), none in a glass of its own beside it; on the left, never an
// empty glass. With it, Basic or Advanced opens a sheet saying what each shows, and Diagnostics' Download is in the Log
// group's header beside its Filter. On a phone, where a panel hands its glass to App's row (lib/glass).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, PAGE, signIn } from './browser.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

/** A phone's page, signed in as the administrator, on Settings' part `part` by its address, past every glass move. */
async function phoneOn(part, width = 390) {
  const context = await d.browser.newContext({ viewport: { width, height: 844 }, isMobile: true, hasTouch: true });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await page.goto(`${PAGE}/#/settings?view=settings:${part}`);
  await page.locator('.page-row .lead').first().waitFor({ state: 'attached', timeout: 20_000 });
  await page.waitForTimeout(1500);
  return { context, page };
}

test("a Settings part's right side is one glass: its mode in the pill's slot, nothing in a glass of its own beside it", async () => {
  const { context, page } = await phoneOn('auth');
  const right = page.locator('.page-row .right');
  const own = await right.locator('.navpill').evaluateAll((els) => els.map((e) => e.innerHTML.slice(0, 80)));
  assert.deepEqual(own, [], 'no button in a glass of its own beside the pill');
  const labels = await right.locator('.pill button').evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')));
  assert.ok(labels.includes('Basic or Advanced'), `the mode in the pill: ${labels.join(', ')}`);
  const mode = labels.indexOf('Basic or Advanced');
  const reset = labels.indexOf('Reset');
  if (reset >= 0) assert.ok(reset < mode, `the page's own (Reset) before the mode: ${labels.join(', ')}`);
  assert.equal(mode, labels.length - 1, `nothing after the mode but the page's action, which Settings has none of: ${labels.join(', ')}`);
  await context.close();
});

test('Basic or Advanced opens a sheet saying what each shows, and the choice is taken', async () => {
  const { context, page } = await phoneOn('auth');
  const mode = page.locator('.page-row .right .pill button[aria-label="Basic or Advanced"]');
  await mode.click();
  const sheet = page.getByRole('dialog', { name: 'Basic or Advanced' });
  await sheet.waitFor({ timeout: 5_000 });
  const choices = await sheet.getByRole('radio').evaluateAll((els) => els.map((e) => e.textContent.replace(/\s+/g, ' ').trim()));
  assert.equal(choices.length, 2, `two choices: ${choices.join(' | ')}`);
  assert.match(choices[0], /^Basic.*settings most need/i, `Basic says what it shows: ${choices[0]}`);
  assert.match(choices[1], /^Advanced.*every one/i, `Advanced says what it shows: ${choices[1]}`);
  await sheet.getByRole('radio').first().click();
  await page.waitForTimeout(500);
  assert.equal(await mode.getAttribute('aria-pressed'), 'false', 'Basic taken: the mode unlit');
  await mode.click();
  await page.getByRole('dialog', { name: 'Basic or Advanced' }).getByRole('radio').nth(1).click();
  await page.waitForTimeout(500);
  assert.equal(await mode.getAttribute('aria-pressed'), 'true', 'Advanced again: lit');
  await context.close();
});

test("Diagnostics' Download is in the Log group's header beside its Filter, not in the bar", async () => {
  const { context, page } = await phoneOn('diagnostics');
  assert.equal(await page.locator('.page-row a[aria-label="Download"]').count(), 0, 'not in the bar');
  const download = page.locator('a[href="/api/diagnostics/download"]').first();
  await download.waitFor({ state: 'attached', timeout: 10_000 });
  const beside = await download.evaluate((a) => !!a.parentElement?.querySelector('button[aria-label="Filter"]'));
  assert.ok(beside, 'beside the Log group\'s Filter, in its header');
  await context.close();
});

test('the left glass is never empty: a crumb line with nothing shown in it is not laid out', async () => {
  // At 260 px the part's name has no room even cut (its least and the spare: lib/rowLayout), so every level of the line
  // goes: first that it truly is empty, then that the line is not laid out (no empty title's extension beside back and up).
  const { context, page } = await phoneOn('auth', 260);
  const seen = await page.evaluate(() => {
    const line = document.querySelector('.page-row .lead .crumbs');
    if (!line) return { line: false };
    const shown = [...line.children].filter((c) => !c.hasAttribute('data-row-gone')).length;
    return { line: true, shown, display: getComputedStyle(line).display };
  });
  assert.ok(seen.line && seen.shown === 0, `at 260 px every level of the line has gone: ${JSON.stringify(seen)}`);
  assert.equal(seen.display, 'none', `and the empty line is not laid out: ${JSON.stringify(seen)}`);
  await context.close();
});
