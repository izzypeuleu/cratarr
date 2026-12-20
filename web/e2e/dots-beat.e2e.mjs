// The playing dots redraw four times a second, not every frame (0.19.9: their `infinite` CSS animation kept the desktop
// app's GPU process at ~117% of a core wherever a playing card showed). Mounted on their own for five seconds: no
// animation runs in them, their look changes about four times a second; still ones never change.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, PAGE, signIn } from './browser.mjs';

let d;
before(async () => (d = await device()));
after(() => d.browser.close());

/** PlayingDots mounted in the page with `props`; then, over `ms`, its running animations and its look's changes. */
const watch = (page, props, ms) =>
  page.evaluate(
    async ({ props, ms }) => {
      const loaded = performance.getEntriesByType('resource').map((e) => e.name);
      const svelte = await import(loaded.find((n) => /\/\.vite\/deps\/svelte\.js/.test(n)));
      const dots = await import(loaded.find((n) => new URL(n).pathname === '/src/lib/PlayingDots.svelte') ?? '/src/lib/PlayingDots.svelte');
      const host = Object.assign(document.createElement('div'), { id: 'dots-host' });
      document.body.append(host);
      const it = svelte.mount(dots.default, { target: host, props });
      let changes = 0;
      new MutationObserver((m) => (changes += m.length)).observe(host, { subtree: true, attributes: true });
      await new Promise((r) => setTimeout(r, ms));
      const running = host.getAnimations({ subtree: true }).filter((a) => a.playState === 'running').length;
      svelte.unmount(it);
      host.remove();
      return { running, changes };
    },
    { props, ms },
  );

test('playing dots: no animation runs, their look steps about four times a second; still ones never change', async () => {
  const context = await d.browser.newContext({ serviceWorkers: 'block' });
  const page = await context.newPage();
  await signIn(page, 'ann');
  await page.goto(`${PAGE}/#/`);
  await page.waitForTimeout(1500);
  const moving = await watch(page, { count: 3 }, 5000);
  assert.equal(moving.running, 0, 'no animation runs in them');
  assert.ok(moving.changes >= 10 && moving.changes <= 3 * 5 * 5, `their look steps, a few times a second (${moving.changes} changes in 5 s)`);
  const still = await watch(page, { count: 3, still: true }, 2000);
  assert.deepEqual(still, { running: 0, changes: 0 }, 'still: nothing changes');
  await context.close();
});
