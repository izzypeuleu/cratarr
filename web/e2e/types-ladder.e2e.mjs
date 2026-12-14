// The types picker's label by fit (APP-1, the owner's ladder; the rules are tests/record-types'): the longest form that fits its
// glass, not a breakpoint. Wide, everything spelled out; at a phone's width, the short form. Albums taken in, EPs and Singles
// left out, each by its own gesture: "Albums excluding EPs, singles" → "Albums excl.".
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const TYPES = '/src/lib/recordTypes.svelte.ts';
let d;
before(async () => (d = await device()));
after(async () => {
  await d.browser.close();
  assert.deepEqual(d.errors, [], 'the page threw nothing');
});

/** The picker's label as drawn, and whether it is whole (no wider than its room). */
const label = (page) =>
  page.evaluate(() => {
    const el = [...document.querySelectorAll('button.shown .label')].find((e) => /^(Records|Albums)/.test(e.textContent ?? ''));
    return el ? { text: el.textContent, whole: el.scrollWidth <= el.clientWidth } : null;
  });

async function shownAt(width, height) {
  const context = await d.browser.newContext({ viewport: { width, height } });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await page.goto(`${PAGE}/#/library`);
  await page.waitForFunction(() => [...document.querySelectorAll('button.shown .label')].some((e) => e.textContent === 'Records'), null, { timeout: 20_000 });
  await inModule(page, TYPES, (m) => void (m.typeGestured('Album', 'tap'), m.typeGestured('EP', 'hold'), m.typeGestured('Single', 'hold')));
  await page.waitForFunction(() => [...document.querySelectorAll('button.shown .label')].some((e) => (e.textContent ?? '').startsWith('Albums')), null, { timeout: 10_000 });
  await page.waitForTimeout(300);
  const shown = await label(page);
  await context.close();
  return shown;
}

test('wide, the label spells out what is taken in and what is left out', async () => {
  assert.deepEqual(await shownAt(1920, 1080), { text: 'Albums excluding EPs, singles', whole: true });
});

// At 360 wide the title's room is ~44 px: the short form itself is cut by the ellipsis, the last fallback (the owner's choice).
test("at a phone's width, the label is the short form", async () => {
  assert.equal((await shownAt(360, 780))?.text, 'Albums excl.');
});
