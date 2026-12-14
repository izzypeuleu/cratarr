import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

// A list read a page at a time as its foot comes into sight (lib/loader's readAtFoot; a crate's, in lib/PlaylistView and
// lib/CrateResults), its IntersectionObserver given by hand. 0.19.2: a crate filtered or searched kept its first page only,
// its foot in sight, as the observer tells of its target only as it crosses into sight or out of it.
const { readAtFoot } = await import('../src/lib/loader.ts');

/** The page's IntersectionObserver, by hand: as the browser's, it tells of a target once as it is observed, then only as
 *  the target crosses into sight or out of it, at the next frame (`frame()`). */
function sight() {
  const where = new Map<object, boolean>();
  const all: Fake[] = [];
  class Fake {
    /** Each target observed, and what was last told of it (null: nothing yet). */
    watched = new Map<object, boolean | null>();
    tell: (es: { isIntersecting: boolean; target: object }[]) => void;
    options?: { rootMargin?: string };
    constructor(tell: (es: { isIntersecting: boolean; target: object }[]) => void, options?: { rootMargin?: string }) {
      this.tell = tell;
      this.options = options;
      all.push(this);
    }
    observe(el: object) {
      this.watched.set(el, null);
    }
    unobserve(el: object) {
      this.watched.delete(el);
    }
    disconnect() {
      this.watched.clear();
    }
  }
  return {
    Observer: Fake as unknown as typeof IntersectionObserver,
    all,
    /** Where the foot is now: in sight or not. */
    put: (el: object, seen: boolean) => void where.set(el, seen),
    frame() {
      for (const o of all)
        for (const [el, told] of [...o.watched]) {
          const now = where.get(el) ?? false;
          if (told === now) continue;
          o.watched.set(el, now);
          o.tell([{ isIntersecting: now, target: el }]);
        }
    },
  };
}

/** Pages asked for, each answered by hand: true, it brought rows (read on); false, none, all read, or it failed. */
function pages() {
  const asked: ((more: boolean) => void)[] = [];
  return {
    read: () => new Promise<boolean>((answer) => asked.push(answer)),
    count: () => asked.length,
    async answer(more: boolean) {
      asked.at(-1)!(more);
      await new Promise((settled) => setImmediate(settled));
    },
  };
}

test('the foot in sight, a page is read; still in sight after it, the next; out of sight, no more', async () => {
  const s = sight();
  const p = pages();
  const foot = {} as Element;
  const reading: boolean[] = [];
  readAtFoot(foot, p.read, { reading: (on: boolean) => reading.push(on), rootMargin: '400px' }, s.Observer);
  assert.equal(s.all[0].options?.rootMargin, '400px', 'read that far ahead of sight');
  s.put(foot, true);
  s.frame();
  assert.equal(p.count(), 1, 'the first page');
  await p.answer(true); // the rows it brought left the foot in sight (a filter kept them out)
  s.frame();
  assert.equal(p.count(), 2, 'read on: the foot still in sight');
  s.put(foot, false); // this one took the foot out of sight
  await p.answer(true);
  s.frame();
  assert.equal(p.count(), 2, 'out of sight: no more');
  s.put(foot, true);
  s.frame();
  assert.equal(p.count(), 3, 'in sight again: the next');
  assert.deepEqual(reading, [true, false, true, false, true], 'reading, as each page is read');
});

test('after a page that brought nothing, or failed, none is read until the foot comes into sight again', async () => {
  const s = sight();
  const p = pages();
  const foot = {} as Element;
  readAtFoot(foot, p.read, {}, s.Observer);
  s.put(foot, true);
  s.frame();
  await p.answer(false);
  s.frame();
  s.frame();
  assert.equal(p.count(), 1, 'not read on');
  s.put(foot, false);
  s.frame();
  s.put(foot, true);
  s.frame();
  assert.equal(p.count(), 2, 'in sight again: asked again');
});

test('one page at a time: told of the foot again while a page is read, it asks for no other', async () => {
  const s = sight();
  const p = pages();
  const foot = {} as Element;
  readAtFoot(foot, p.read, {}, s.Observer);
  s.put(foot, true);
  s.frame();
  s.put(foot, false);
  s.frame();
  s.put(foot, true);
  s.frame();
  assert.equal(p.count(), 1);
  await p.answer(true);
  s.frame();
  assert.equal(p.count(), 2, 'then on, the foot in sight');
});

test('let go while a page is read (the list gone, another crate), it reads no further and is not reading from then', async () => {
  const s = sight();
  const p = pages();
  const foot = {} as Element;
  const reading: boolean[] = [];
  const end = readAtFoot(foot, p.read, { reading: (on: boolean) => reading.push(on) }, s.Observer);
  s.put(foot, true);
  s.frame();
  end();
  assert.deepEqual(reading, [true, false], 'not reading, at once');
  await p.answer(true);
  s.frame();
  assert.equal(p.count(), 1, 'nothing more read');
  assert.deepEqual(reading, [true, false], 'the page that landed changed nothing');
});

const lib = new URL('../src/lib/', import.meta.url);
const read = (path: string) => readFileSync(new URL(path, lib), 'utf8');

test("both crate feet read through readAtFoot, the foot's mark moving while a page is read", () => {
  for (const f of ['PlaylistView.svelte', 'CrateResults.svelte']) {
    const s = read(f);
    assert.match(s, /return readAtFoot\(\s*el,/, f);
    assert.match(s, /reading: \(on\) => \(loadingMore = on\)/, f);
    assert.doesNotMatch(s, /new IntersectionObserver\(\s*async/, `${f}: no observer of its own for its foot`);
  }
  assert.match(read('CrateResults.svelte'), /reading: \(on\) => \(loadingMore = on\), rootMargin: '400px'/);
});
