import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { Paths } from '../src/lib/markMotion.ts';

// The mark in motion over time (lib/markMotion's markClock, drawn by lib/MarkLoader), on frames given by hand: it moves
// only where it can be seen, and a crate's foot (more of the crate read as it comes into sight) only while a page of it is
// read. 0.19.2: a long crate's foot, out of sight under its first page, drew the mark every frame while its panel was open.
const { NOTHING, VARIANTS, WHOLE, markClock, paths } = await import('../src/lib/markMotion.ts');

/** Frames as the page asks for them (requestAnimationFrame), given by hand. */
function frames() {
  let id = 0;
  const asked = new Map<number, (now: number) => void>();
  const at = (now: number) => {
    const due = [...asked.values()];
    asked.clear();
    for (const tick of due) tick(now);
  };
  return {
    asked,
    request: (tick: (now: number) => void) => {
      asked.set(++id, tick);
      return id;
    },
    cancel: (n: number) => {
      asked.delete(n);
    },
    at,
    /** A frame every 16 ms from `from` to `to`. */
    run: (from: number, to: number) => {
      for (let t = from; t <= to; t += 16) at(t);
    },
  };
}

/** A clock on frames given by hand, playing the Turn after its Reveal: what it drew, and how often it was done. */
function clock() {
  const f = frames();
  const drawn: Paths[] = [];
  const ends = { done: 0 };
  const c = markClock(
    (p: Paths) => drawn.push(p),
    () => ends.done++,
    f,
    () => 'turn',
  );
  return { c, f, drawn, ends };
}

test('out of sight it asks for no frame; in sight it moves', () => {
  const { c, f, drawn } = clock();
  assert.equal(f.asked.size, 0, 'nothing asked before it is known to be seen');
  c.seen(true);
  f.run(0, 5000);
  assert.ok(drawn.length > 200, `drawn frame after frame in sight (${drawn.length})`);
  c.seen(false);
  assert.equal(f.asked.size, 0, 'out of sight: no frame asked');
  const was = drawn.length;
  f.run(5016, 60_000);
  assert.equal(drawn.length, was, 'and none drawn');
});

test('seen again, it goes on where it stopped: the time out of sight is not counted', () => {
  const { c, f, drawn } = clock();
  c.seen(true);
  f.at(1000); // the Reveal starts
  f.at(1400);
  assert.deepEqual(drawn.at(-1), paths(VARIANTS.reveal.at(400)));
  c.seen(false);
  f.run(1416, 90_000);
  c.seen(true);
  f.at(90_000);
  assert.deepEqual(drawn.at(-1), paths(VARIANTS.reveal.at(400)), 'where it stopped');
  f.at(90_100);
  assert.deepEqual(drawn.at(-1), paths(VARIANTS.reveal.at(500)), 'and on from there');
});

test('made still out of sight it is done at once, drawn as nothing; in sight, the Vanish after the variation playing', () => {
  const away = clock();
  away.c.seen(true);
  away.f.run(0, 3000);
  away.c.seen(false);
  away.c.still();
  assert.equal(away.ends.done, 1, 'done at once: no one would see its Vanish');
  assert.deepEqual(away.drawn.at(-1), NOTHING);
  away.c.seen(true);
  assert.equal(away.f.asked.size, 0, 'nothing more to draw');

  const here = clock();
  here.c.seen(true);
  here.f.run(0, 1000);
  here.c.still();
  assert.equal(here.ends.done, 0, 'not before its Vanish');
  here.f.run(1016, 20_000);
  assert.equal(here.ends.done, 1);
  assert.deepEqual(here.drawn.at(-1), NOTHING, 'vanished');
  assert.equal(here.f.asked.size, 0);
  assert.ok(
    here.drawn.some((p) => JSON.stringify(p) === JSON.stringify(WHOLE)),
    'the Reveal it was playing played to its end first',
  );

  // Out of sight while it vanishes: done then.
  const going = clock();
  going.c.seen(true);
  going.f.run(0, 1000);
  going.c.still();
  going.f.run(1016, 2400); // its Vanish begun
  assert.equal(going.ends.done, 0);
  going.c.seen(false);
  assert.equal(going.ends.done, 1);
  assert.deepEqual(going.drawn.at(-1), NOTHING);
});

test("not moving (a crate's foot while no page of it is read) it rests whole after the variation playing, and asks for no frame until it moves", () => {
  const { c, f, drawn } = clock();
  c.move(false);
  c.seen(true);
  f.run(0, 1600); // its Reveal plays once it is seen
  f.run(1616, 10_000);
  assert.equal(f.asked.size, 0, 'at rest: no frame asked');
  assert.deepEqual(drawn.at(-1), WHOLE, 'the whole mark');

  c.move(true);
  assert.equal(f.asked.size, 1, 'moving again');
  f.run(10_016, 11_000); // the rest ends, the Turn begins
  const turning = drawn.length;
  c.move(false);
  f.run(11_016, 12_000);
  assert.ok(drawn.length > turning, 'the Turn plays on');
  assert.equal(f.asked.size, 1);
  f.run(12_016, 20_000);
  assert.equal(f.asked.size, 0, 'then rests');
  assert.deepEqual(drawn.at(-1), WHOLE);
});

const lib = new URL('../src/lib/', import.meta.url);
const read = (path: string) => readFileSync(new URL(path, lib), 'utf8');

test("every mark is drawn by the clock where it is seen; a crate's foot moves only while a page of it is read", () => {
  const mark = read('MarkLoader.svelte');
  assert.match(mark, /markClock\(/, 'MarkLoader plays the clock');
  assert.match(mark, /new IntersectionObserver\(/, 'told where it can be seen');
  assert.match(mark, /<svg bind:this=\{svg\}/);
  assert.equal(read('Asking.svelte').match(/<MarkLoader size=\{Math\.min\(size, most\)\} \{moving\} \/>/g)?.length, 2, 'Asking hands its `moving` on');
  for (const f of ['PlaylistView.svelte', 'CrateResults.svelte']) {
    const s = read(f);
    assert.match(s, /let loadingMore = \$state\(false\);/, f);
    assert.match(s, /<Asking size=\{40\} now room="given" moving=\{loadingMore\}/, f);
  }
});
