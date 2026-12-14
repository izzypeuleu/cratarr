// The preferences on the account (lib/accountPrefsRule.ts, decision 0101 point 14): per preference the latest change
// wins, the account's when as late; what changed here goes where the server holds none, a default never; one value reads
// the same however its keys were put together. Two accounts on one device: tests/isolated/two-accounts.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { canon, meet } = await import('../src/lib/accountPrefsRule.ts');

test('the later change wins, the account\'s when as late', () => {
  assert.equal(meet({ changed: 9 }, 5), 'take');
  assert.equal(meet({ changed: 5 }, 9), 'send');
  assert.equal(meet({ changed: 5 }, 5), 'take');
});

test('the server holding none: this device sends its own, a default nothing', () => {
  assert.equal(meet(undefined, 7), 'send');
  assert.equal(meet(undefined, undefined), null);
});

test('a default here takes whatever the account holds', () => {
  assert.equal(meet({ changed: 0 }, undefined), 'take');
});

test('one value reads the same whatever order its keys came in', () => {
  assert.equal(canon({ b: 1, a: { d: [2, { y: 1, x: 0 }], c: null } }), canon({ a: { c: null, d: [2, { x: 0, y: 1 }] }, b: 1 }));
  assert.notEqual(canon([1, 2]), canon([2, 1]), 'a list keeps its order');
  assert.equal(canon(undefined), 'null');
});

// LI10 (3) (SCENARIOS-LB.md LI10): a value the server refuses is never sent again; the account's is taken instead. Not reached, it
// waits for the next compare. The whole path: tests/isolated/refused-preference.test.ts.
test("after a failed send: refused with words, the account's value is taken; not reached, it waits", async () => {
  const { afterSend } = await import('../src/lib/accountPrefsRule.ts');
  const rows: [unknown, 'take' | 'wait'][] = [
    [{ message: 'No library cratarr//media/Archive', generic: false, status: 400 }, 'take'],
    [{ message: 'This key only reads.', generic: false, status: 403 }, 'take'],
    [{ message: 'Cannot reach the Cratarr server', generic: false }, 'wait'],
    [{ message: 'Server returned 400', generic: true, status: 400 }, 'wait'],
    [{ message: 'Something broke', generic: false, status: 500 }, 'wait'],
    [new TypeError('no network'), 'wait'],
    [null, 'wait'],
  ];
  for (const [e, want] of rows) assert.equal(afterSend(e), want, JSON.stringify(e));
});

test("a send's answer: the server's time taken only for the value still here; changed again meanwhile, nothing of it", async () => {
  const { afterAnswer } = await import('../src/lib/accountPrefsRule.ts');
  // Held as sent, nothing changed since: its time becomes this device's.
  assert.equal(afterAnswer('"a"', '"a"', '"a"'), 'adopt');
  // A later change of another device's held instead: it becomes this device's.
  assert.equal(afterAnswer('"a"', '"b"', '"a"'), 'take');
  // Changed again here while it was on its way (a pick, then Back at once; the Library's type, 2026-12-04): neither its time
  // nor its value taken, as the answer would date the newer change as the older and the server keep the older.
  assert.equal(afterAnswer('"a"', '"a"', '"b"'), 'keep');
  assert.equal(afterAnswer('"a"', '"c"', '"b"'), 'keep');
});
