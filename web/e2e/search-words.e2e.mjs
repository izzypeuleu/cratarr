// e2e: real server (scripts/browser-e2e.sh): the fixture library's own words, searched as the page searches them (with the
// account's libraries switched off), each found. 0.18.10 and 0.18.11's runs read "none" for every one ("Nothing found for
// house"): accounts.e2e switched off ann's one library and kept it so, and every file after it signed in as ann.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, inModule, signIn } from './browser.mjs';

const PREFS = '/src/lib/prefs.svelte.ts';
/** Words the fixtures hold (server/crates/app/src/fixtures.rs: genres House, Electronic, Downtempo; the artist Kite Theory). */
const WORDS = ['house', 'electronic', 'downtempo', 'kite'];

/** Each word: "found" where the search, asked as the page asks it (its libraries switched off as `without`), lists anything. */
const searched = (page, words) =>
  inModule(
    page,
    PREFS,
    async (m, ws) => {
      const out = {};
      for (const w of ws) {
        const q = new URLSearchParams({ q: w, limit: '3' });
        for (const l of m.prefs.hiddenLibraries) q.append('without', l);
        const r = await (await fetch(`/api/search?${q}`)).json();
        out[w] = Object.values(r.groups ?? {}).some((g) => g.items.length) ? 'found' : 'none';
      }
      return out;
    },
    words,
  );

let d;
before(async () => {
  d = await device();
  await signIn(d.page, 'ann');
});
after(async () => {
  assert.deepEqual(d.errors, [], 'the page threw nothing');
  await d.browser.close();
});

test("the fixtures' words are found by the account every file signs in as, after every file before it", async () => {
  const hidden = await inModule(d.page, PREFS, (m) => [...m.prefs.hiddenLibraries]);
  assert.deepEqual(hidden, [], "none of ann's libraries switched off: a file before this one left none so");
  assert.deepEqual(await searched(d.page, WORDS), Object.fromEntries(WORDS.map((w) => [w, 'found'])));
});
