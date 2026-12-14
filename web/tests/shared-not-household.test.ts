// "Shared", never "household", on the page (the owner, 2026-12-06; 0.18.11): the tags' source is "Shared tags", Settings' Libraries
// says a main library is "the music everyone here shares", and a file's words say "the shared tags" (the server's, incoming's
// fixes: pinned there). The stored WordSource value `household` stays, renamed with 0.20's stored names.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("the tags' source is Shared tags", () => {
  // lib/words' sources' names (sourceNames), the stored id kept.
  assert.match(read('lib/words.svelte.ts'), /\n  household: 'Shared tags',\n/);
});

test("Settings' Libraries: a main library is the music everyone here shares", () => {
  const part = read('lib/settings/LibrariesPart.svelte');
  assert.match(part, /Main library: the music everyone here shares/);
});

test('no page word says household', () => {
  for (const f of ['lib/words.svelte.ts', 'lib/settings/LibrariesPart.svelte']) {
    const shown = read(f).split('\n').filter((l) => !/^\s*(\/\/|\/?\*)/.test(l) && /household/i.test(l) && !/^\s*household:/.test(l));
    assert.deepEqual(shown, [], f);
  }
});
