// e2e: stand-in (it drives the stand-in through views.mjs's standin(): a real Cratarr has no switch to go out of reach)
// One offline mode (plans.md, decision 0112's point-release item): with Cratarr out of reach, a page answers from the device where
// it can and says one line where it can't, and nothing else: no toast nobody asked for, no raw error, no invitation to what can't
// be done. The gaps e2e/offline-pages' table found, each a red.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';
import { libraryFromIndex, standin } from './views.mjs';

let d;
before(async () => {
  d = await device();
  await signIn(d.page, 'ann');
  // Every toast said from just before Cratarr goes: its words and where it was said from (lib/toast's fail, watched).
  await libraryFromIndex(d.page, {
    beforeDown: (page) =>
      inModule(page, '/src/lib/toast.svelte.ts', (m) => {
        window.__toasts = [];
        const fail = m.toast.fail.bind(m.toast);
        m.toast.fail = (e, said) => {
          window.__toasts.push({ said, error: e instanceof Error ? e.message : String(e), from: (new Error().stack ?? '').split('\n').slice(2, 8).join(' < ') });
          return fail(e, said);
        };
      }),
  });
});
after(async () => {
  await standin(d.page, 'up').catch(() => {});
  await d.browser.close();
});

const lines = (page) => page.evaluate(() => [...document.querySelectorAll('p.away')].filter((e) => e.getBoundingClientRect().height > 0).map((e) => e.textContent.trim()));
const notices = (page) => page.evaluate(() => [...document.querySelectorAll('p.notice')].filter((e) => e.getBoundingClientRect().height > 0).map((e) => e.textContent.trim()));

test('going out of reach raises no toast by itself: what can\'t be done is said in its place, once', async () => {
  await d.page.waitForTimeout(5000);
  const said = await d.page.evaluate(() => window.__toasts);
  assert.deepEqual(said, [], `toasts nobody asked for: ${JSON.stringify(said)}`);
});

test("global search out of reach: the device's nothing as Cratarr's, then Find more music's one line in Beyond's place, never a raw error", async () => {
  await d.page.goto(`${PAGE}/#/home`);
  await inModule(d.page, '/src/lib/pageView.svelte.ts', (m, w) => void (m.pageView.query = w), 'kite theory');
  await d.page.waitForTimeout(2500);
  const said = await lines(d.page);
  assert.ok(said.includes('Find more music needs Cratarr.'), `Beyond's one line out of reach: ${JSON.stringify(said)}`);
  const text = await d.page.locator('section.global').first().innerText();
  assert.match(text, /Nothing in Cratarr for “kite theory”\./, "the device's index found nothing, said as before 0.19's fold");
  assert.deepEqual(await notices(d.page), [], 'no raw error');
  await inModule(d.page, '/src/lib/pageView.svelte.ts', (m) => void (m.pageView.query = ''));
});

test("Settings' part beside its list says one line, not the raw error", async () => {
  await d.page.goto(`${PAGE}/#/settings?view=settings:libraries`);
  await d.page.waitForTimeout(2500);
  assert.deepEqual((await notices(d.page)).filter((n) => /Cannot reach/.test(n)), [], 'no raw out-of-reach error');
  assert.ok((await lines(d.page)).some((l) => /needs Cratarr\.$|need Cratarr\.$/.test(l)), `its one line: ${JSON.stringify(await lines(d.page))}`);
});

test('Home with none of its sections shown says Home needs Cratarr, not the rest of it', async () => {
  await d.page.goto(`${PAGE}/#/home`);
  await d.page.waitForTimeout(3000);
  const shown = await d.page.evaluate(() => [...document.querySelectorAll('main section h2, main .head h2')].filter((e) => e.getBoundingClientRect().height > 0).length);
  const said = await lines(d.page);
  if (shown === 0) assert.deepEqual(said, ['Home needs Cratarr.'], `nothing of Home shown: ${JSON.stringify(said)}`);
  else assert.deepEqual(said, ['The rest of Home needs Cratarr.'], `${shown} sections shown: ${JSON.stringify(said)}`);
});
