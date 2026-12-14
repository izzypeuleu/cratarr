// The artist panel's facts inside the panel's gutter (plans.md, 0.19's changes; the owner's tablet, 2026-12-04): on a wide panel
// the facts (Style, Era, AudioMuse's line) stand beside the artist's records, and an artist with none of their own (one track on
// another's record) had them flush against the panel's edge, while the title and "Appears on" kept the gutter. The stand-in
// has no artists, so the panel's asks are answered here (e2e/views: an artist of one track on another's record).
import assert from 'node:assert/strict';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { device, inModule, PAGE, signIn } from './browser.mjs';
import { oneTrackArtist } from './views.mjs';

let d;
before(async () => (d = await device()));
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

test("an artist with no records of their own: their facts keep the panel's gutter, as Appears on does", async () => {
  // No service worker: the page's asks go to the network, where the stubs answer them (a worker's own fetches pass page.route
  // by, and the stand-in said "Not here." to the artist's).
  const context = await d.browser.newContext({ viewport: { width: 1920, height: 1200 }, serviceWorkers: 'block' });
  const page = await context.newPage();
  page.on('pageerror', (e) => d.errors.push(String(e)));
  await signIn(page, 'ann');
  // The panel over the page, as wide as the window (a tablet's), so the facts stand beside the records (ArtistBody: from a
  // 640 px panel); beside the page the panel is narrower and keeps them folded in its header.
  await inModule(page, '/src/lib/prefs.svelte.ts', (m) => void (m.prefs.sidebar = false));
  await oneTrackArtist(page, 'Orbit Lane');
  // What the panel asked of Cratarr, for a failure to say what it had.
  const asked = [];
  page.on('request', (r) => r.url().includes('/api/') && asked.push(`${r.method()} ${new URL(r.url()).pathname}${new URL(r.url()).search}`));
  await page.goto(`${PAGE}/#/library?view=${encodeURIComponent('artist:cratarr/Orbit Lane')}`);
  const facts = page.locator('aside.profile[aria-label="Profile"]').first();
  try {
    await facts.waitFor({ state: 'visible', timeout: 20_000 });
  } catch {
    const shot = join(tmpdir(), 'artist-facts.png');
    await page.screenshot({ path: shot });
    const seen = await page.evaluate(() => {
      const beside = document.querySelector('.beside');
      const width = (el) => (el ? Math.round(el.getBoundingClientRect().width) : null);
      return {
        beside: width(beside),
        withProfile: beside?.classList.contains('with-profile') ?? null,
        asides: [...document.querySelectorAll('aside')].map((a) => `${a.className}|${a.getAttribute('aria-label')}|${getComputedStyle(a).display}|${width(a)}`),
        appears: !!document.querySelector('section[aria-label="Appears on"]'),
        panel: (document.querySelector('.playlist-layer, .panel, [aria-label="Playlist"]')?.textContent ?? '').replace(/\s+/g, ' ').slice(0, 300),
      };
    });
    assert.fail(`the facts never showed: ${JSON.stringify(seen)}; asked: ${asked.join(', ')}; screenshot ${shot}`);
  }
  await page.locator('section[aria-label="Appears on"]').first().waitFor({ state: 'visible', timeout: 20_000 });
  await page.waitForTimeout(800);
  const seen = await page.evaluate(() => {
    const aside = document.querySelector('aside.profile[aria-label="Profile"]');
    // Where its words begin: its first text, as drawn.
    const walker = aside ? document.createTreeWalker(aside, NodeFilter.SHOW_TEXT, { acceptNode: (n) => (n.textContent?.trim() ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP) }) : null;
    const text = walker?.nextNode();
    const range = text ? Object.assign(document.createRange(), {}) : null;
    if (range && text) range.selectNodeContents(text);
    const first = range ?? aside?.firstElementChild;
    // The heading's words (lib/SectionHead: its row padded 16 px from the panel's edge).
    const heading = document.querySelector('section[aria-label="Appears on"] .head h2');
    const left = (el) => (el ? Math.round(el.getBoundingClientRect().left) : null);
    return { facts: left(first ?? aside), appears: left(heading), panel: left(aside?.closest('.beside')) };
  });
  assert.ok(seen.facts !== null && seen.appears !== null, `both found: ${JSON.stringify(seen)}`);
  assert.ok(seen.facts >= seen.appears, `the facts start in the gutter, as Appears on's heading does: ${JSON.stringify(seen)}`);
  await context.close();
});
