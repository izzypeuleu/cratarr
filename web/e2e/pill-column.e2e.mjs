// e2e: stand-in (it drives the stand-in through views.mjs's standin(): a real Cratarr has no switch to go out of reach)
// The page's pill always in the page's column (plans.md, 0.19's changes; the owner's tablet, 2026-12-04): the row of glass was
// fixed to the window, its right worked out from the panel's width, and the glass's motion glided the jump of its place, so for
// a moment after a record opened beside the page, the Library's pill stood over the panel. At 1920 by
// 1200, from just before a record opens until half a second after, every frame: the pill inside the page's column.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, signIn } from './browser.mjs';
import { libraryFromIndex, standin } from './views.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

/** From just before `open()` until 600 ms after, every animation frame: the pill as drawn (its buttons: lib/glassMotion lays the
 *  pill's box out at once and moves what is in it by translate, which their rects include) and the page's column. Logged where
 *  either moved, so a run that passes says what it saw too. */
async function sample(page, open) {
  const frames = await page.evaluate(async (open) => {
    const seen = [];
    let going = true;
    const look = () => {
      const buttons = [...document.querySelectorAll('.page-row .right .pill button')].map((b) => b.getBoundingClientRect()).filter((r) => r.width > 0);
      const col = document.querySelector('.content > .page');
      if (buttons.length && col) {
        const b = col.getBoundingClientRect();
        const [left, right] = [Math.min(...buttons.map((r) => r.left)), Math.max(...buttons.map((r) => r.right))];
        seen.push({ t: Math.round(performance.now()), pill: [Math.round(left), Math.round(right)], page: [Math.round(b.left), Math.round(b.right)] });
      }
      if (going) requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
    await new Promise((r) => setTimeout(r, 100));
    new Function(`return (${open})()`)();
    await new Promise((r) => setTimeout(r, 600));
    going = false;
    return seen;
  }, open.toString());
  console.log(`frames where the pill or the column moved: ${JSON.stringify(frames.filter((f, k, a) => k === 0 || f.pill.join() !== a[k - 1].pill.join() || f.page.join() !== a[k - 1].page.join()))}`);
  return frames;
}

test("a record opened beside the page: the page's pill never leaves the page's column", async () => {
  const context = await d.browser.newContext({ viewport: { width: 1920, height: 1200 }, bypassCSP: true });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  // The stand-in lists no records: the Library's are what the device keeps (e2e/views).
  await libraryFromIndex(page);
  const pill = page.locator('.page-row .right .pill').first();
  await pill.waitFor({ state: 'visible', timeout: 20_000 });
  await page.waitForTimeout(1000);
  const frames = await sample(page, () => document.querySelector('li[data-subject] button[aria-label^="View "]')?.click());
  assert.ok(frames.length > 10, `frames seen: ${frames.length}`);
  // The tablet's case: nothing beside the page until the record opens beside it, so its column narrows (lib/live's
  // inSidebar). Without that, nothing here could cross into the panel, and the test would prove nothing.
  const [first, last] = [frames[0], frames.at(-1)];
  assert.ok(last.page[1] < first.page[1] - 100, `the record opened beside the page, its column narrowed: ${JSON.stringify({ first, last })}`);
  const out = frames.filter((f) => f.pill[1] > f.page[1] + 0.5 || f.pill[0] < f.page[0] - 0.5);
  const columns = [...new Set(frames.map((f) => f.page.join('-')))];
  assert.deepEqual(out, [], `every frame, the pill inside the page column (the column's places over the run: ${columns.join(', ')})`);
  await standin(page, 'up');
  await context.close();
});

test("a glass's row moved by the layout while its contents change: what stays never glides from where the row was", async () => {
  // The tablet's case as the code has it: lib/glassMotion moves a glass part when something in it changes (a child, a class),
  // and a move of the row it stands in, made in the same frame by the layout (a panel opened beside the page), was glided with
  // it, from where the row was. Built here on the real glassPart: a fixed row, a pill of two buttons; the row's right moved 400 px
  // while a third button comes; every frame after, the first button never stands past the row's new edge.
  const context = await d.browser.newContext({ viewport: { width: 1920, height: 1200 }, bypassCSP: true });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  const run = await inModule(page, '/src/lib/glassMotion.ts', async (m) => {
    const reduced = document.documentElement.dataset.motion === 'off' || matchMedia('(prefers-reduced-motion: reduce)').matches;
    const row = document.createElement('div');
    Object.assign(row.style, { position: 'fixed', top: '300px', left: '0px', right: '0px', display: 'flex', justifyContent: 'flex-end', zIndex: '99' });
    const pill = document.createElement('span');
    Object.assign(pill.style, { position: 'relative', display: 'flex' });
    const button = (t) => Object.assign(document.createElement('button'), { textContent: t, style: 'width:44px;height:44px;flex:none' });
    const glass = Object.assign(document.createElement('span'), { className: 'glass', style: 'position:absolute;inset:0' });
    pill.append(glass, button('A'), button('B'));
    row.append(pill);
    document.body.append(row);
    m.glassPart({ radius: 26 })(pill);
    await new Promise((r) => setTimeout(r, 400));
    const seen = [];
    let going = true;
    let changedAt = Infinity;
    const look = () => {
      seen.push({ t: performance.now(), right: Math.round(pill.children[1].getBoundingClientRect().right) });
      if (going) requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
    await new Promise((r) => setTimeout(r, 60));
    changedAt = performance.now();
    row.style.right = '400px';
    pill.append(button('C'));
    await new Promise((r) => setTimeout(r, 400));
    going = false;
    const edge = Math.round(row.getBoundingClientRect().right);
    row.remove();
    return { reduced, edge, after: seen.filter((f) => f.t > changedAt).map((f) => f.right) };
  });
  assert.equal(run.reduced, false, 'motion on (else nothing would glide, and this would prove nothing)');
  assert.ok(run.after.length > 5, `frames seen after the change: ${run.after.length}`);
  assert.deepEqual(run.after.filter((r) => r > run.edge), [], `the first button never past the row's new edge ${run.edge} (its rights: ${run.after.join(', ')})`);
  await context.close();
});
