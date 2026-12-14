// Where lib/Hold's loading sign goes (0.19.1, the owner, 2026-12-08, from 0.19.0's staging): where the next step's content
// comes, below the backdrop held from the step before, never over it. With nothing held, the middle of what can be seen of
// the place, as before.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { signBox, SIGN_ROOM } = await import('../src/lib/holdSign.ts');

const frame = { left: 100, right: 500, top: 0, bottom: 800 };

test('nothing held: the whole of the place that can be seen', () => {
  assert.deepEqual(signBox(frame, null, 700), { left: 100, width: 400, top: 0, height: 700 });
});

test('a place scrolled up past the window: from the window top', () => {
  assert.deepEqual(signBox({ ...frame, top: -50 }, null, 900), { left: 100, width: 400, top: 0, height: 800 });
});

test('a backdrop held over the top of the place: the sign below it, never over it', () => {
  const box = signBox(frame, 360, 700);
  assert.deepEqual(box, { left: 100, width: 400, top: 360, height: 340 });
});

test('the held backdrop scrolled half away: below what is left of it', () => {
  assert.deepEqual(signBox(frame, 120, 700), { left: 100, width: 400, top: 120, height: 580 });
});

test('a held backdrop filling all but a sliver: the sign keeps its room at the foot, the fade\'s end', () => {
  const box = signBox(frame, 690, 700);
  assert.ok(box);
  assert.equal(box.height, SIGN_ROOM);
  assert.equal(box.top + box.height, 700);
});

test('nothing of the place seen: no sign', () => {
  assert.equal(signBox({ ...frame, top: 900, bottom: 1200 }, null, 700), null);
  assert.equal(signBox({ ...frame, right: 100 }, null, 700), null);
});
