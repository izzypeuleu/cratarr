// The screen held awake while the car layout shows (lib/carMode holdScreen): a phone that sleeps drops its audio session,
// and in the car that reads as "nothing plays". Against a browser stood in for - navigator.wakeLock, the document and the
// one listener the module adds are the test's, and are put back as they were - so that a lock asked for, one dropped when
// the page hides, one asked for again when it comes back, one let go on the way out and one that arrives after the page
// has let go are each seen. The events are the module's own listener called, not DOM events dispatched.
import { afterEach, test } from 'node:test';
import assert from 'node:assert/strict';

const { holdScreen } = await import('../src/lib/carMode.svelte.ts');

const g = globalThis as Record<string, unknown>;
const NAMES = ['navigator', 'document'] as const;
/** What the page found around it as a test stood its browser in, put back after it (another file's stand-ins included,
 *  which is why this is taken as the test starts and not as this file loads). */
const put = new Map<string, PropertyDescriptor | undefined>();
afterEach(() => {
  for (const [k, descriptor] of put) {
    if (descriptor) Object.defineProperty(g, k, descriptor);
    else delete g[k];
  }
  put.clear();
});

/** A lock as a browser hands one over. */
type Lock = { released: number; release(): Promise<void> };
const lockOf = (): Lock => {
  const lock: Lock = { released: 0, release: () => (lock.released++, Promise.resolve()) };
  return lock;
};

/** A browser with a wake lock, or one without: the requests it was asked, and a way to hand one back. */
function browser({ visibility = 'visible' as 'visible' | 'hidden', wakeLock = true } = {}) {
  if (put.size === 0) for (const k of NAMES) put.set(k, Object.getOwnPropertyDescriptor(g, k));
  const listeners = new Set<() => void>();
  const doc = {
    visibilityState: visibility,
    addEventListener(type: string, fn: () => void) {
      if (type === 'visibilitychange') listeners.add(fn);
    },
    removeEventListener(type: string, fn: () => void) {
      if (type === 'visibilitychange') listeners.delete(fn);
    },
  };
  const asked: string[] = [];
  const arrivals: ((lock: Lock) => void)[] = [];
  const nav: Record<string, unknown> = {};
  if (wakeLock) {
    nav.wakeLock = {
      request: (what: string) => {
        asked.push(what);
        return new Promise<Lock>((ok) => arrivals.push(ok));
      },
    };
  }
  Object.defineProperty(g, 'navigator', { value: nav, configurable: true, writable: true });
  Object.defineProperty(g, 'document', { value: doc, configurable: true, writable: true });
  /** The lock the browser hands back for the nth request; the module takes it on the next turn. */
  const arrive = async (n = 0) => {
    const lock = lockOf();
    arrivals[n](lock);
    await new Promise((r) => setImmediate(r));
    return lock;
  };
  /** The page hidden or shown, as the browser says it: the module's listener, called. */
  const show = (state: 'visible' | 'hidden') => {
    doc.visibilityState = state;
    for (const fn of [...listeners]) fn();
  };
  return { asked, arrivals, listeners, arrive, show };
}

test('a lock is asked for once, for the screen, as the layout shows', async () => {
  const page = browser();
  const letGo = holdScreen();
  assert.deepEqual(page.asked, ['screen']);
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(page.asked, ['screen'], 'once, not once per turn');
  assert.equal(page.listeners.size, 1, 'and the page is watched for coming back');
  letGo();
});

test('nothing is asked while the page is hidden, not even when it is told so again', () => {
  const page = browser({ visibility: 'hidden' });
  const letGo = holdScreen();
  assert.deepEqual(page.asked, [], 'a hidden page holds nothing');
  page.show('hidden');
  assert.deepEqual(page.asked, [], 'and says nothing of a page that is still hidden');
  letGo();
});

test('a lock goes when the page hides and is asked for again when it comes back', async () => {
  const page = browser();
  const letGo = holdScreen();
  const first = await page.arrive();
  assert.equal(first.released, 0, 'held while the page shows');
  page.show('hidden');
  assert.equal(first.released, 1, 'a lock is dropped when the page hides: it must not be kept');
  assert.deepEqual(page.asked, ['screen'], 'nothing asked for while hidden');
  page.show('visible');
  assert.deepEqual(page.asked, ['screen', 'screen'], 'asked for again, as it returned');
  const second = await page.arrive(1);
  page.show('hidden');
  assert.equal(second.released, 1, 'and the one it was given then goes too');
  assert.equal(first.released, 1, 'a drop is one release, not another of an old lock');
  letGo();
});

test('a second showing while a lock is still on its way is not a second request', async () => {
  const page = browser();
  const letGo = holdScreen();
  page.show('visible');
  page.show('visible');
  assert.deepEqual(page.asked, ['screen'], 'one request out is one, whatever the page says again');
  const lock = await page.arrive();
  page.show('visible');
  assert.deepEqual(page.asked, ['screen'], 'and a lock already held is not asked for again');
  page.show('hidden');
  assert.equal(lock.released, 1, 'it is dropped as the page hides');
  letGo();
});

test('a lock that arrives while the page is hidden is released at once, not kept', async () => {
  const page = browser();
  const letGo = holdScreen();
  assert.deepEqual(page.asked, ['screen'], 'asked for while the page showed');
  page.show('hidden');
  const late = await page.arrive();
  assert.equal(late.released, 1, 'the lock asked for before the page hid goes as it arrives, never held while hidden');
  page.show('visible');
  assert.deepEqual(page.asked, ['screen', 'screen'], 'the page coming back asks for its own');
  const back = await page.arrive(1);
  assert.equal(back.released, 0, 'held, because the page shows by then');
  letGo();
  assert.equal(back.released, 1, 'and let go on the way out');
});

test('letting go releases the lock it holds and stops watching the page', async () => {
  const page = browser();
  const letGo = holdScreen();
  const lock = await page.arrive();
  letGo();
  assert.equal(lock.released, 1, 'the held lock is let go');
  assert.equal(page.listeners.size, 0, 'and the page is no longer watched');
  page.show('visible');
  assert.deepEqual(page.asked, ['screen'], 'nothing is asked for after it has let go');
});

test('a lock that arrives after the page has let go is released, not kept', async () => {
  const page = browser();
  const letGo = holdScreen();
  assert.deepEqual(page.asked, ['screen'], 'asked for');
  letGo();
  const late = await page.arrive();
  assert.equal(late.released, 1, 'the lock that came too late is released at once');
});

test('where the browser has no wake lock nothing is held and nothing throws', () => {
  const page = browser({ wakeLock: false });
  const letGo = holdScreen();
  assert.doesNotThrow(() => {
    page.show('visible');
    page.show('hidden');
    letGo();
  });
  assert.deepEqual(page.asked, [], 'there is nothing to ask');
  // Nor where there is no navigator at all: an old browser, or a test that never stood one in.
  delete (g as { navigator?: unknown }).navigator;
  assert.doesNotThrow(() => {
    const off = holdScreen();
    off();
  });
});
