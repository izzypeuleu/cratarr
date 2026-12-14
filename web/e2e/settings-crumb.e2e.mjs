// Settings' crumb on a phone (plans.md, 0.19's changes: the bar's glass). A part's name always shows in its glass, cut
// with … at the least, never gone while there is room for it. Found on a phone: Settings › Authentication showed no
// crumb at all, not even its name, though the pill beside it held two buttons. So it was a miscount of the row's room
// (lib/glassRow), not a want of room. Red until the row counts its fixed parts as they end up, not as they are while
// a glass moves (lib/glassMotion).
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

test("a Settings part's name shows on a phone, cut at the least, never gone", async () => {
  const context = await d.browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  // Authentication by its address (lib/addresses: a part opened by its address shows whole, Basic or not).
  await page.goto(`${PAGE}/#/settings?view=settings:auth`);
  const here = page.locator('.page-row .here-box').first();
  await here.waitFor({ state: 'attached', timeout: 20_000 });
  // Past every glass move (lib/glassMotion: well under a second), then the row as it stays.
  await page.waitForTimeout(1500);
  const seen = await here.evaluate((el) => {
    // What the row had to count, for a failure to say where the room went: the row's width, and each part in it laid
    // out (its tag and class, its width, whether the row took it as gone), down to the pieces.
    const row = el.closest('[data-row]');
    const parts = [];
    const walk = (n, depth) => {
      for (const c of n.children) {
        const s = getComputedStyle(c);
        if (s.display === 'none' || s.position === 'absolute' || s.position === 'fixed') continue;
        const name = `${c.tagName.toLowerCase()}.${[...c.classList].join('.')}`;
        parts.push(`${'  '.repeat(depth)}${name} ${Math.round(c.getBoundingClientRect().width)}${c.hasAttribute('data-row-gone') ? ' gone' : ''}`);
        if (depth < 4) walk(c, depth + 1);
      }
    };
    if (row) walk(row, 0);
    return {
      gone: el.hasAttribute('data-row-gone'),
      width: el.getBoundingClientRect().width,
      text: (el.textContent ?? '').trim(),
      row: row ? row.clientWidth : null,
      parts,
    };
  });
  // And what the row itself last decided (lib/glassRow's rowStateOf): its room, the pieces it counted, those it showed,
  // the ids it holds. A crumb gone that the row doesn't hold, or holds and showed, is a mark left stale.
  const state = await inModule(page, '/src/lib/glassRow.svelte.ts', (m) => {
    const el = document.querySelector('.page-row .here-box');
    return el ? m.rowStateOf(el) : null;
  });
  const said = `\nthe row ${seen.row} px:\n${seen.parts.join('\n')}\nits decision: ${JSON.stringify(state)}`;
  assert.equal(seen.text, 'Authentication', `the part's name in its crumb${said}`);
  assert.equal(seen.gone, false, `its name is never gone for a miscount${said}`);
  assert.ok(seen.width >= 48, `shown at least cut to 48 px (${Math.round(seen.width)})${said}`);
  await context.close();
});
