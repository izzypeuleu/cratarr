// 0.19 (the owner 2026-12-07): the player's cover ring turned while nothing waited, the window hidden too: NowPlaying drew its
// own copy of the cover wait, its ring always in the page and only faded out, a third of a core spent on a ring nobody saw. One
// cover wait (lib/CoverWait): told whether its cover waits (`waiting`), it shows the sign after the loader's one wait
// (LOADER_AFTER_MS) and draws its ring only while it shows; the player's header and an album's or crate's opening are its callers.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, relative } from 'node:path';

const LIB = fileURLToPath(new URL('../src/lib/', import.meta.url));
const read = (f: string) => readFileSync(join(LIB, f), 'utf8');
const svelte = (dir: string): string[] =>
  readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? svelte(join(dir, e.name)) : e.name.endsWith('.svelte') ? [relative(LIB, join(dir, e.name)).replaceAll('\\', '/')] : [],
  );

test('the cover wait draws its ring only while it shows, and the player\'s header is one of its callers', () => {
  const wait = read('CoverWait.svelte');
  assert.match(wait, /waiting(?:\s*=\s*false)?\s*,?[^}]*\}\s*:\s*\{[^}]*waiting: boolean/, 'told whether its cover waits');
  assert.doesNotMatch(wait, /opening\(/, 'what waits is the caller\'s to say');
  assert.match(wait, /\{#if on\}<ProgressRing\b/, 'the ring only while the sign shows');
  assert.match(wait, /const on = \$derived\(waiting && slow\)/, 'gone the moment it no longer waits (the new cover at once)');
  const player = read('NowPlaying.svelte');
  assert.match(player, /<CoverWait\b[^>]*\bwaiting=\{coverComing\(\)\}/, "the header's wait is the one cover wait");
  assert.doesNotMatch(player, /COVER_WAIT_MS|<ProgressRing\b/, 'no wait or ring of its own');
});

test('a cover wait and a spinning ring over a cover are drawn in CoverWait alone', () => {
  const files = svelte(LIB);
  assert.deepEqual(files.filter((f) => /\bcover-wait\b/.test(read(f))), ['CoverWait.svelte'], 'the cover wait has one place');
  assert.deepEqual(
    files.filter((f) => /<ProgressRing\b[^>]*\bspin\b/.test(read(f))).sort(),
    ['CoverPlay.svelte', 'CoverWait.svelte', 'PlaylistView.svelte'],
    "spinning rings: the cover wait's, and the busy rings of a cover's play and the action bar",
  );
  assert.deepEqual(files.filter((f) => /<CoverWait\b[^>]*\bsubject=/.test(read(f))), [], 'every caller says whether it waits');
});

// The owner (2026-12-07): a play is blocked only where it is impossible, and a cover waiting (an album or crate being opened, the
// player's next picture) never makes it so. The cover wait dims what is under it and turns its ring; every tap goes through. A
// play that can't be is its control's own business (disabled, busy), never the wait's.
test('the cover wait never takes a tap', () => {
  const wait = read('CoverWait.svelte');
  assert.doesNotMatch(wait, /pointer-events:\s*auto/, 'no state of it takes taps');
  assert.doesNotMatch(wait, /\bholds\b/, 'nothing to ask it to hold them');
  assert.match(wait, /pointer-events: none/, 'taps go through it');
  const files = svelte(LIB);
  assert.deepEqual(files.filter((f) => /<CoverWait\b[^>]*\bholds=/.test(read(f))), [], 'no caller asks it to hold or pass taps');
});
