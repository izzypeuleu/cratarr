// e2e: real server (scripts/browser-e2e.sh): it saves, reads its words through search, edits with the crate's rev; the stand-in has none.
// 0.18.12, the owner's crate item (trunk plans.md "For a point release"), in a real browser against a real server
// (scripts/browser-e2e.sh): a crate grabbed is saved, words typed in its sentence are saved too (its rev with the save), it is
// deleted after Delete asks, every view of it closed, and a new crate's builder shows. And every start shows the builder, the page
// throwing nothing. Today the builder threw on a draft with no libraries left out (`bind:off={undefined}`), an edited crate's save
// was refused (no rev), the menu deleted at once and left "That crate is gone."
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, signIn } from './browser.mjs';

const PANEL = '/src/lib/panel.svelte.ts';
const CRATES = '/src/lib/crates.svelte.ts';
const QUICK = '/src/lib/quickCrates.svelte.ts';
const viewed = (page) => inModule(page, PANEL, (m) => m.panel.viewed);
/** The panel's view once `ok` says so of it, read in the page's own panel module (`inModule`): an `import` of the bare path is a
 *  second copy, whose view said `crate:new` at once (0.18.11's real-server run: the new crate's id read as `new`). */
async function viewedUntil(page, ok, what) {
  const end = Date.now() + 15_000;
  for (;;) {
    const v = await viewed(page);
    if (ok(v)) return v;
    if (Date.now() > end) assert.fail(`${what}: the panel shows ${v}`);
    await new Promise((go) => setTimeout(go, 100));
  }
}
const listed = (page) => inModule(page, CRATES, (m) => (m.crates.list ?? []).map((c) => ({ id: c.id, name: c.name })));
const editor = (page) => page.locator('.editor').first();
/** The year chip "1990s", as a sentence reads it. */
const NINETIES = { term: '1990s', reading: { kind: 'year', value: '1990-1999', label: '1990s' }, others: [] };

let d;
before(async () => {
  d = await device();
  await signIn(d.page, 'ann', '/#/crates');
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

// The tests reach the page's own modules (0.18.11's gate: the browser's list of what it loaded kept 250 entries, crates.svelte.ts
// fell past them, and `inModule` imported a second copy whose list was empty and whose panel said `crate:new` at once). Each module
// a test reads is one the page loaded, found where `inModule` looks for it.
test("the tests find the page's own modules", async () => {
  for (const path of [PANEL, CRATES, QUICK]) {
    const loaded = await d.page.evaluate((p) => performance.getEntriesByType('resource').some((e) => new URL(e.name).pathname === p), path);
    assert.ok(loaded, `${path}: the page's own, where inModule finds it`);
  }
});

test('grabbed, saved, words typed in its sentence saved, deleted after asking, then a new crate', async () => {
  const p = d.page;
  await inModule(p, QUICK, (m, chip) => m.grabCrate([chip]), NINETIES);
  await editor(p).waitFor({ timeout: 15_000 });
  await p.getByRole('button', { name: 'Save', exact: true }).click();
  await viewedUntil(p, (v) => v?.startsWith('crate:'), 'the new crate shown');
  const id = (await viewed(p)).slice('crate:'.length);
  const list = await listed(p);
  // Not there, it says what the page held: its list and the list's error (0.18.11's real-server run failed here, saying neither).
  const error = await inModule(p, CRATES, (m) => m.crates.error);
  assert.ok(list.some((c) => c.id === id && c.name), `the new crate in the list, named, at once: ${JSON.stringify({ id, list, error })}`);

  // Words typed at the sentence's end: its edit mode, then saved (an edited crate saves again: its rev with it). A word the
  // fixture library holds (its files' genre Electronic): a word it lacks finds nothing, so the sentence takes nothing and no
  // edit begins, as the page should (the real server's run read "rock", which no fixture holds, from 0.18.11 to 0.19.1).
  const words = p.getByRole('textbox', { name: 'More words for the crate' });
  await words.fill('electronic');
  await words.press('Enter');
  await viewedUntil(p, (v) => v === `crate-edit:${id}`, 'its edit mode');
  await editor(p).waitFor({ timeout: 15_000 });
  await p.getByRole('button', { name: 'Save', exact: true }).click();
  await viewedUntil(p, (v) => v === `crate:${id}`, 'the crate again');
  assert.equal(await p.getByText("The crate wasn't saved").count(), 0, 'saved');

  // Delete asks first; then every view of it closes and the list no longer holds it.
  await p.getByRole('button', { name: /^Menu of / }).first().click();
  await p.getByRole('menuitem', { name: 'Delete crate' }).click();
  assert.ok(await listed(p).then((l) => l.some((c) => c.id === id)), 'not deleted before it is confirmed');
  await p.getByRole('menuitem', { name: 'Delete', exact: true }).click();
  await viewedUntil(p, (v) => v === null, 'the panel closed');
  assert.ok(!(await listed(p)).some((c) => c.id === id), 'gone from the list at once');
  assert.equal(await p.getByText('That crate is gone.').count(), 0, 'never left on "That crate is gone."');

  await inModule(p, CRATES, (m) => m.startCrate(''));
  await editor(p).waitFor({ timeout: 15_000 });
});

test('every start shows the builder: New crate, Start a crate from it, the filter’s crate, Grab a crate, words typed', async () => {
  const p = d.page;
  const starts = [
    ['New crate', (m) => m.startCrate(''), CRATES],
    ['Start a crate from it', (m) => m.startCrate('From it', [{ axis: 'year', not: false, value: { kind: 'range', min: 1990, max: 1999 } }]), CRATES],
    ['the filter’s crate', (m) => m.startCrate('', [{ axis: 'year', not: false, value: { kind: 'range', min: 2000, max: 2009 } }]), CRATES],
    ['Grab a crate', (m) => m.grabCrate([{ term: '1990s', reading: { kind: 'year', value: '1990-1999', label: '1990s' }, others: [] }]), QUICK],
    ['words typed', (m) => m.openQuickCrate('dub'), QUICK],
  ];
  for (const [what, start, path] of starts) {
    await inModule(p, PANEL, (m) => m.closePlaylist());
    await inModule(p, path, start);
    await editor(p).waitFor({ timeout: 15_000 }).catch(() => assert.fail(`${what}: the builder never showed`));
    assert.deepEqual(d.errors, [], `${what}: nothing thrown`);
  }
});
