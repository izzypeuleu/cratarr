// One rule for every layer in front of the page (lib/scrollLock): the document held while any is open, counted for nested ones.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const style: Record<string, string> = { overflow: 'auto', overscrollBehavior: '' };
(globalThis as { document?: unknown }).document = { documentElement: { style } };
const { lockScroll, scrollHolds } = await import('../src/lib/scrollLock.ts');

test('the document held while any layer is open, as it was once the last lets go', () => {
  const a = lockScroll();
  assert.deepEqual([style.overflow, style.overscrollBehavior, scrollHolds()], ['hidden', 'none', 1]);
  const b = lockScroll();
  a();
  a();
  assert.deepEqual([style.overflow, scrollHolds()], ['hidden', 1], 'the inner one still open; a second let-go is nothing');
  b();
  assert.deepEqual([style.overflow, style.overscrollBehavior, scrollHolds()], ['auto', '', 0]);
});
