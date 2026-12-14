// Find more music, global search's Beyond since 0.19's fold (e2e/find-fold shows it in a browser): SB29, a failed next page says
// so with Try again and never ends the list as if it were all; new words forget it. The page takes a whole app to run, so its
// source is read.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const results = read('lib/GlobalResults.svelte');
const search = read('lib/globalSearch.svelte.ts');

test('SB29: a failed next page of Beyond says so with Try again, and never ends the list as if it were all', () => {
  assert.ok(search.includes("globalSearch.beyondFailed = e instanceof Error ? e.message : 'The search could not be asked';"));
  assert.ok(!/catch[^}]*done: true/.test(search.slice(search.indexOf('export async function moreBeyond'))), 'a failure is no end');
  assert.ok(results.includes('<Notice text={globalSearch.beyondFailed} onretry={beyondAgain} away="Search needs Cratarr." />'));
  // While it is said, nothing asks again by itself; Try again asks once.
  assert.ok(results.includes('!globalSearch.beyond.done && !globalSearch.beyondFailed}<li class="more" {@attach nearEnd(moreBeyond)}></li>'));
  assert.match(search, /export function beyondAgain\(\) \{\n  globalSearch\.beyondFailed = null;\n  void moreBeyond\(\);\n\}/);
});

test('new words close Beyond and forget its failure', () => {
  assert.match(search, /globalSearch\.beyondOpen = false;\n      globalSearch\.beyondFailed = null;/);
});

test('no page of its own: no Find page, no button to one', () => {
  assert.throws(() => read('Find.svelte'));
  assert.ok(!results.includes('Find more music</button>'));
  assert.ok(!results.includes("addressOf('find'"));
});

test("a Beyond artist opens their page as the Find page did: by their id here, else their MusicBrainz id, a failure said", () => {
  assert.ok(results.includes(`openArtistPage(artistOpen({ id: x.artist, mbid: x.mbid, name: x.name })).catch((e) => toast.fail(e, "Their page couldn't be opened"))`));
  assert.ok(results.includes('onclick={() => openBeyondArtist(x)}'));
});
