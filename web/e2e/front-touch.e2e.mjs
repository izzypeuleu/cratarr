// e2e: stand-in (it drives the stand-in through views.mjs's standin(): a real Cratarr has no switch to go out of reach)
// What is in front always takes the touch (plans.md, 0.19's changes; the owner's phone, 2026-12-04): a press on a menu sheet's
// head (just under its title, between the card and the first entry) moved the page behind it instead of the sheet. On a phone,
// each kind of sheet and menu opened in turn: over a grid of points on it, the topmost element is the sheet's; and a touch drag
// on its head (a real one, through the browser's touch events) moves the sheet or its list, never what is behind it. A failure
// names the element found or what scrolled, so the run says what to fix.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';
import { discoverAlike, libraryFromIndex, standin } from './views.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

/** The sheet in front: the last modal dialog shown. */
const FRONT = () => [...document.querySelectorAll('[role="dialog"][aria-modal="true"]')].filter((e) => e.getBoundingClientRect().height > 0).at(-1) ?? null;

/** Over a grid of points on the sheet in front, any whose topmost element is not the sheet's: where, and what is there. */
async function misses(page) {
  return page.evaluate((front) => {
    const sheet = new Function(`return (${front})()`)();
    if (!sheet) return ['no sheet in front'];
    const r = sheet.getBoundingClientRect();
    const out = [];
    for (let i = 0; i < 5; i++)
      for (let j = 0; j < 8; j++) {
        const x = r.left + 6 + ((r.width - 12) * i) / 4;
        const y = r.top + 6 + ((Math.min(r.height, innerHeight - r.top) - 12) * j) / 7;
        const el = document.elementFromPoint(x, y);
        if (el && !sheet.contains(el)) out.push(`(${Math.round(x)}, ${Math.round(y)}): ${el.tagName.toLowerCase()}.${[...el.classList].join('.')}`);
      }
    return out;
  }, FRONT.toString());
}

/** Every scroller outside the sheet in front, and the window: their places now (the same elements each time it is asked). */
async function behind(page) {
  return page.evaluate((front) => {
    const sheet = new Function(`return (${front})()`)();
    const w = window;
    w.__behind ??= [...document.querySelectorAll('*')].filter((el) => !sheet?.contains(el) && el.scrollHeight > el.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(el).overflowY));
    const out = { window: Math.round(scrollY) };
    w.__behind.forEach((el, i) => (out[`${el.tagName.toLowerCase()}.${[...el.classList].join('.')}#${i}`] = Math.round(el.scrollTop)));
    return out;
  }, FRONT.toString());
}

/** A finger's drag on the page, through the browser's own touch events (as a phone's). */
async function drag(cdp, x, y, dy) {
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
  for (let k = 1; k <= 8; k++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y + (dy * k) / 8 }] });
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
}

/** Toasts said meanwhile (their words, for the report), then dismissed: a toast stands over sheets by design (z 45, its body
 *  swiped away), so it is in front where it is; what is probed is the sheet. */
const said = [];
async function toastsAway(page) {
  const words = await page.evaluate(() => [...document.querySelectorAll('.toast')].map((t) => (t.textContent ?? '').replace(/\s+/g, ' ').trim()));
  said.push(...words);
  if (words.length) console.log(`toasts over a sheet: ${JSON.stringify(words)}`);
  for (let k = 0; k < 5 && (await page.locator('.toast').count()); k++) {
    await inModule(page, '/src/lib/toast.svelte.ts', (m) => m.toast.dismiss());
    await page.waitForTimeout(150);
  }
}

/** The sheet in front checked: its points its own, and a drag on its head moving nothing behind it. */
async function frontTakes(page, cdp, what) {
  await page.waitForFunction(new Function(`return !!(${FRONT})()`), null, { timeout: 10_000 });
  await page.waitForTimeout(600);
  await toastsAway(page);
  assert.deepEqual(await misses(page), [], `${what}: every point on the sheet is the sheet's`);
  // A finger's drag from anywhere on the sheet's head (under its top to past where its first entry begins: the owner's press fell
  // between the card and the first entry), each 140 px up.
  const heads = await page.evaluate((front) => {
    const r = new Function(`return (${front})()`)().getBoundingClientRect();
    return [8, 24, 40, 56, 72, 88].filter((dy) => dy < r.height - 8).map((dy) => ({ x: Math.round(r.left + r.width / 2), y: Math.round(r.top + dy) }));
  }, FRONT.toString());
  for (const head of heads) {
    await page.evaluate(() => void (window.__behind = undefined));
    const was = await behind(page);
    await drag(cdp, head.x, head.y, -140);
    await page.waitForTimeout(400);
    if (!(await page.evaluate(new Function(`return !!(${FRONT})()`)))) break; // the drag sent the sheet away: its own move
    assert.deepEqual(await behind(page), was, `${what}: a drag from ${head.y - Math.round(heads[0].y - 8)} px under its top moves nothing behind it`);
  }
  await page.keyboard.press('Escape');
  await page.waitForTimeout(400);
}

test('on a phone, every kind of sheet and menu takes the touch in front of the page', async () => {
  // bypassCSP: the probes are built in the page from their text (one helper shared by them).
  const context = await d.browser.newContext({ viewport: { width: 412, height: 915 }, isMobile: true, hasTouch: true, bypassCSP: true, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  const cdp = await context.newCDPSession(page);
  await signIn(page, 'ann');

  // The stand-in lists no records: the Library's are what the device keeps (e2e/views).
  await libraryFromIndex(page);
  // A record's menu: its row's ⋮ (the Library's rows, the default layout; a long press on the cover is the cover button's
  // own, which lib/longpress leaves to it).
  await inModule(page, '/src/lib/prefs.svelte.ts', (m) => void (m.prefs.albumLayout = 'rows'));
  await page.locator('li[data-subject] button[aria-label^="Menu of "]').first().click({ timeout: 20_000 });
  await frontTakes(page, cdp, "a record's menu");
  // The pill's sheets: the filter and View.
  await page.locator('.page-row .right .pill button.funnel').first().click();
  await frontTakes(page, cdp, 'the filter sheet');
  await page.locator('.page-row .right .pill button[aria-label="View"]').first().click();
  await frontTakes(page, cdp, 'the View sheet');
  // A choice's sheet: Basic or Advanced in Settings' part (Cratarr back: Settings is its).
  await standin(page, 'up');
  await page.goto(`${PAGE}/#/settings?view=settings:auth`);
  await page.locator('.page-row .right .pill button[aria-label="Basic or Advanced"]').first().click({ timeout: 20_000 });
  await frontTakes(page, cdp, 'a choice sheet');
  // The owner's own case: Discover › Alike, a card's menu (its sheet with the card on top), answered by the test (e2e/views).
  const card = await discoverAlike(page);
  await page.goto(`${PAGE}/#/discover`);
  await page.locator(`button.open[aria-label="${card.album} by ${card.artist}"]`).first().click({ timeout: 20_000 });
  await frontTakes(page, cdp, "a Discover card's menu (Alike)");
  // What was said meanwhile, as the run's own record (none expected but Cratarr's being out of reach while it was down).
  console.log(`toasts said: ${JSON.stringify(said)}`);
  await context.close();
});

/** A phone, signed in, the Library as the device keeps it, with the page behind made tall and scrolled into, so a scroll chained to it
 *  shows either way (asserted, or the probe proves nothing). */
/** A record's menu opened where the page stands: Playwright's click scrolls its button into view first, which took the page
 *  behind back to its top (0022's first run: scrollY 0 at the press). Asserted still scrolled once the sheet is up. */
async function menuInPlace(page) {
  await page.waitForSelector('li[data-subject] button[aria-label^="Menu of "]', { state: 'attached', timeout: 20_000 });
  const y = await page.evaluate(() => scrollY);
  await page.evaluate(() => document.querySelector('li[data-subject] button[aria-label^="Menu of "]').click());
  await page.waitForFunction(new Function(`return !!(${FRONT})()`), null, { timeout: 10_000 });
  assert.equal(await page.evaluate(() => scrollY), y, 'the page behind where it stood once the sheet is up');
}

async function phoneOverTallPage(viewport) {
  const context = await d.browser.newContext({ viewport, isMobile: true, hasTouch: true, bypassCSP: true, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  const cdp = await context.newCDPSession(page);
  await signIn(page, 'ann');
  await libraryFromIndex(page);
  await inModule(page, '/src/lib/prefs.svelte.ts', (m) => void (m.prefs.albumLayout = 'rows'));
  const room = await page.evaluate(() => {
    const tall = Object.assign(document.createElement('div'), { style: 'height:2400px', ariaHidden: 'true' });
    document.querySelector('.content > .page')?.append(tall);
    scrollTo(0, 400);
    return { y: scrollY, most: document.documentElement.scrollHeight - innerHeight };
  });
  assert.ok(room.y >= 300 && room.most - room.y >= 300, `the page behind can move both ways: ${JSON.stringify(room)}`);
  return { context, page, cdp };
}

test("a sheet whose entries fit: a finger held on an entry and moved up never scrolls the page behind", async () => {
  // The owner, 2026-12-04, live on the phone (Discover › Alike, a record's menu; recorded over CDP): the sheet below 92dvh, its
  // entries fitting, `.body` with nothing to scroll; the finger on an entry, small moves while held; the one scroll was the
  // document's. Down, the sheet takes the press (lib/sheetDrag's touchMove prevents it); UP, the page does. Suspects, named:
  // touch-action stops at the nearest scroll container (`.body`, overflow-y: auto), so the sheet's `none` doesn't reach its
  // entries; `.body` has nothing to scroll, so the pan chains to the document; sheetDrag prevents only a move down from the top;
  // nothing locks the document while a sheet is open.
  const { context, page, cdp } = await phoneOverTallPage({ width: 412, height: 882 });
  await menuInPlace(page);
  await page.waitForTimeout(600);
  await toastsAway(page);
  const at = await page.evaluate((front) => {
    const s = new Function(`return (${front})()`)();
    const body = s.querySelector('.body');
    const entries = [...s.querySelectorAll('[role="menuitem"]')].filter((e) => e.getBoundingClientRect().height > 0);
    const mid = entries[Math.floor(entries.length / 2)]?.getBoundingClientRect();
    return { fits: !!body && body.scrollHeight <= body.clientHeight + 1, n: entries.length, x: mid && Math.round(mid.left + mid.width / 2), y: mid && Math.round(mid.top + mid.height / 2) };
  }, FRONT.toString());
  assert.ok(at.fits && at.n >= 3, `a record's menu whose entries fit: ${JSON.stringify(at)}`);
  const was = await page.evaluate(() => Math.round(scrollY));
  assert.ok(was >= 300, `the page behind still scrolled into at the press, so a chain would show: ${was}`);
  // Two ways a finger is given (say which one shows it): the browser's touch events, held, in small steps up then down; then
  // the browser's own scroll gesture from a touch at the same point, upward.
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: at.x, y: at.y }] });
  for (let k = 1; k <= 12; k++) {
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: at.x, y: at.y - 5 * k }] });
    await page.waitForTimeout(16);
  }
  const afterUp = await page.evaluate(() => Math.round(scrollY));
  for (let k = 11; k >= -12; k--) {
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: at.x, y: at.y - 5 * k }] });
    await page.waitForTimeout(16);
  }
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await page.waitForTimeout(400);
  const afterTouch = await page.evaluate(() => Math.round(scrollY));
  let afterGesture = afterTouch;
  if (await page.evaluate(new Function(`return !!(${FRONT})()`))) {
    await cdp.send('Input.synthesizeScrollGesture', { x: at.x, y: at.y, yDistance: -60, gestureSourceType: 'touch', speed: 300, preventFling: true });
    await page.waitForTimeout(400);
    afterGesture = await page.evaluate(() => Math.round(scrollY));
  }
  const seen = { was, afterUp, afterTouch, afterGesture };
  console.log(`a fitting sheet, a finger up from an entry: ${JSON.stringify(seen)}`);
  assert.deepEqual(
    [afterUp, afterTouch, afterGesture],
    [was, was, was],
    `the document behind moved (${JSON.stringify(seen)}): ${afterUp !== was || afterTouch !== was ? 'by touch events' : ''}${afterGesture !== afterTouch ? ' by the scroll gesture' : ''}`,
  );
  await standin(page, 'up');
  await context.close();
});

test('a sheet at its full height, its list scrolling: a hold and drag on its head or its list never moves the page behind', async () => {
  // The owner, 2026-12-04, live on the phone: a press on a menu sheet's head while the sheet was at its full height, held and
  // moved, moved the page behind. At full height (lib/MenuSheet: 92dvh at most) its entries scroll in `.body` (overflow-y: auto,
  // no overscroll-behavior), and a press just under the card falls in that scroller: the suspect is its scroll chaining to the
  // page's once it reaches its end. On a shorter phone, so a record's menu reaches it.
  const { context, page, cdp } = await phoneOverTallPage({ width: 412, height: 640 });
  await menuInPlace(page);
  await page.waitForTimeout(600);
  await toastsAway(page);
  const sheet = await page.evaluate((front) => {
    const s = new Function(`return (${front})()`)();
    const body = s.querySelector('.body');
    const r = s.getBoundingClientRect();
    const b = body?.getBoundingClientRect();
    return { top: Math.round(r.top), height: Math.round(r.height), full: Math.round(innerHeight * 0.92), scrolls: !!body && body.scrollHeight > body.clientHeight + 1, body: b ? { top: Math.round(b.top), bottom: Math.round(b.bottom) } : null };
  }, FRONT.toString());
  assert.ok(sheet.scrolls && sheet.height >= sheet.full - 2, `the sheet at its full height, its list scrolling: ${JSON.stringify(sheet)}`);
  const scrolled = await page.evaluate(() => Math.round(scrollY));
  assert.ok(scrolled >= 300, `the page behind still scrolled into at the first press: ${scrolled}`);
  // From its head down into its list's top: each drag both ways, held, the page behind checked after each.
  const x = 206;
  const heights = [sheet.top + 20, sheet.top + 60, sheet.body.top - 4, sheet.body.top + 8, sheet.body.top + 40, sheet.body.top + 90];
  for (const y of heights)
    for (const dy of [-140, 140]) {
      if (!(await page.evaluate(new Function(`return !!(${FRONT})()`)))) break;
      await page.evaluate(() => void (window.__behind = undefined));
      const was = await behind(page);
      await drag(cdp, x, y, dy);
      await page.waitForTimeout(400);
      if (!(await page.evaluate(new Function(`return !!(${FRONT})()`)))) break; // the sheet sent away: its own move
      assert.deepEqual(await behind(page), was, `a drag of ${dy} px from ${y - sheet.top} px under the sheet's top (its list from ${sheet.body.top - sheet.top}) moves nothing behind it`);
    }
  await standin(page, 'up');
  await context.close();
});
