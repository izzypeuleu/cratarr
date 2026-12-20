// PR #9's second review: one sound at a time whichever source starts (a Bandcamp page and a card's thirty seconds take turns in
// both orders), and nothing left sounding once Discover is left. The page is a component, which no test here compiles, so its own
// source is checked to set the two up as the fixture does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const src = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

/** The body of `preview` (its text from `from` to `to`) in Discover's source. */
const preview = () => {
  const page = src('Discover.svelte');
  return page.slice(page.indexOf('const preview = (a: DiscoverAlbum)'), page.indexOf('// What went wrong with'));
};

test("a Deezer card's play stops the local player first, as a Bandcamp card's stops the thirty seconds", () => {
  const body = preview();
  assert.match(body, /local\.index >= 0 && !local\.paused\) togglePlay\(\);/, 'the player paused for it, as a held cover does (lib/preview)');
  assert.ok(body.indexOf('togglePlay') < body.indexOf('hear(a.key'), 'paused before the thirty seconds start, never over them');
  assert.match(body, /stopHearing\(\);/, 'the other way round: a Bandcamp card stops the thirty seconds');
});

test('leaving Discover stops the thirty seconds', () => {
  assert.match(src('Discover.svelte'), /\$effect\(\(\) => \(\) => stopHearing\(\)\);/, "its teardown: the page gone, its audio not left sounding");
});
