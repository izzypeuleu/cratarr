// e2e: stand-in (it drives the stand-in through its own address or reads the stand-in's own data: a real Cratarr has neither)
// The backdrop held from step to step (0.19; the owner): the panel moving from one record to the next mounts a fresh view
// (lib/Hold, keyed on the panel's step), unseen until it is ready, the place's own ground showing meanwhile. The photo
// behind the cover's place (--flow-photo, `.hero.flowing`) is not content: the old step's stays there until the next
// step's shows, then crosses over to it; never a frame without it. A record's single cover in a short, wide window stands
// in its flow, on the photo. Offline (the device's library), as e2e/offline does, so its records are there.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

const PREFS = '/src/lib/prefs.svelte.ts';
const standin = (page, what) => page.evaluate((w) => fetch(`/api/standin/${w}`).then((r) => r.json()), what);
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
let context;
let page;
before(async () => {
  d = await device();
  context = await d.browser.newContext({ deviceScaleFactor: 2 });
  page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  await until(() => inModule(page, '/src/lib/deviceSync.svelte.ts', (m) => [m.indexSync.rev, m.indexSync.covers]), ([index, covers]) => index !== null && index === covers, 'the index', 60_000);
  await standin(page, 'down');
  await inModule(page, PREFS, (m) => void (m.prefs.albumLayout = 'rows'));
  await page.goto(`${PAGE}/#/library`);
  await page.locator('li[data-subject] img').first().waitFor({ timeout: 45_000 });
  await page.setViewportSize({ width: 900, height: 500 });
});
after(async () => {
  await standin(page, 'up').catch(() => {});
  await context?.close();
  await d.browser.close();
  assert.deepEqual(d.errors, [], 'the page threw nothing');
});

/** Whether the photo shows at the middle of where the cover's place is: some element there, seen, with a picture behind it. */
const photoAt = () =>
  page.evaluate(() => {
    const r = document.querySelector('.hero')?.getBoundingClientRect();
    if (!r) return false;
    return document.elementsFromPoint(r.left + r.width / 2, r.top + r.height / 2).some((e) => getComputedStyle(e).visibility === 'visible' && getComputedStyle(e).backgroundImage.includes('url('));
  });

test("from one record's panel to the next: the photo behind the cover's place never goes, and the next one's shows after", async () => {
  await page.getByRole('button', { name: 'View Second Wind' }).first().click();
  await until(photoAt, (on) => on === true, "the first record's cover on the photo");
  // Every frame from the step on, at the place the cover stood.
  await page.evaluate(() => {
    const r = document.querySelector('.hero').getBoundingClientRect();
    const x = r.left + r.width / 2;
    const y = r.top + r.height / 2;
    window.__frames = [];
    // Each frame a backdrop is held: whether it carries the hero's fade as it stood (0.19.1: a straight foot showed).
    window.__fades = [];
    const fade = document.querySelector('.hero');
    const foot = fade && getComputedStyle(fade, '::after');
    window.__heroFade = foot && foot.content !== 'none' ? foot.backgroundImage : null;
    const tick = () => {
      for (const e of document.querySelectorAll('.hold-backdrop')) {
        const b = e.getBoundingClientRect();
        window.__fades.push(
          [...e.querySelectorAll('*')].some((c) => {
            const f = c.getBoundingClientRect();
            return getComputedStyle(c).backgroundImage.includes('gradient') && Math.abs(f.bottom - b.bottom) < 1 && f.height > 0;
          }),
        );
      }
      // What lib/Hold keeps there takes no pointer (elementsFromPoint passes it by): looked for by where it is.
      const held = [...document.querySelectorAll('.hold-backdrop')].some((e) => {
        const b = e.getBoundingClientRect();
        return b.left <= x && x <= b.right && b.top <= y && y <= b.bottom && Number(getComputedStyle(e).opacity) > 0.5 && getComputedStyle(e).backgroundImage.includes('url(');
      });
      const photo = held || document.elementsFromPoint(x, y).some((e) => getComputedStyle(e).visibility === 'visible' && getComputedStyle(e).backgroundImage.includes('url('));
      window.__frames.push(photo);
      if (window.__frames.length < 240) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.evaluate(() => (location.hash = '#/library?view=album%3Acratarr%2Fal-10'));
  await until(() => page.evaluate(() => window.__frames.length), (n) => n >= 240, 'the frames', 20_000);
  const frames = await page.evaluate(() => window.__frames);
  const gaps = frames.map((on, i) => (on ? -1 : i)).filter((i) => i >= 0);
  assert.deepEqual(gaps, [], `frames without the photo, of ${frames.length}`);
  // The held layer as the hero stood: its photo and its fade into the panel, never a straight foot.
  assert.ok(await page.evaluate(() => window.__heroFade?.includes('gradient')), "the hero's own fade, seen before the step");
  const fades = await page.evaluate(() => window.__fades);
  assert.ok(fades.length > 0, 'a backdrop held while the next step got ready');
  assert.deepEqual(fades.filter((on) => !on), [], `held frames without the hero's fade, of ${fades.length}`);
  // The next record's own: its panel shown, its cover on the photo, nothing of the old one's held over it.
  assert.ok(await page.evaluate(() => location.hash.includes('al-10')), 'the next record open');
  assert.equal(await photoAt(), true);
  assert.equal(await page.evaluate(() => document.querySelectorAll('.hold-backdrop').length), 0, 'the held photo gone once the next shows');
});
