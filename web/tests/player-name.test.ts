// This browser's name as a Play On player, and the numbers it is given (lib/playerName): a name that grows past what
// the server takes locks the page out for good (the owner's Safari on iOS, 2026-12-22: 45 characters after two accounts
// took the device, and every connect past 64 refused, an EventSource saying nothing of why).
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { NAME_MOST, fitsName, freeName, ownName, rootName } = await import('../src/lib/playerName.ts');

test('a name that grew to the limit is not grown past it', () => {
  const grown = ownName('Chrome on Mac (ilse) (Ismael) (ilse) (Ismael) (ilse) (Ismael)', 'ilse', []);
  assert.ok([...grown].length <= NAME_MOST, `${grown} is ${[...grown].length} characters`);
  assert.equal(rootName(grown), 'Chrome on Mac');
});

test("the cap is the server's", () => {
  assert.equal(fitsName(' '), false, 'empty once trimmed');
  assert.equal(fitsName('a\nb'), false, 'a control character');
  assert.equal(fitsName('x'.repeat(NAME_MOST)), true);
  assert.equal(fitsName('x'.repeat(NAME_MOST + 1)), false);
});

test('a free name counts from the root', () => {
  assert.equal(freeName('Chrome on Mac', [{ name: 'Chrome on Mac' }]), 'Chrome on Mac 2');
});

test('a root drops the account suffixes and the numbers', () => {
  assert.equal(rootName('Safari on iOS (ilse) (Ismael) (ilse) 2'), 'Safari on iOS');
});

test('an account added to a short name, as before', () => {
  assert.equal(ownName('Safari on iOS', 'ilse', []), 'Safari on iOS (ilse)');
});

test('a name the account already ends with is numbered, as before', () => {
  assert.equal(ownName('Safari on iOS (ilse)', 'ilse', [{ name: 'Safari on iOS (ilse)' }]), 'Safari on iOS (ilse) 2');
});

// A name of a length here, this device's own, with no account suffix on it: the custom name a page was named with.
const custom = (n: number) => 'Edge on Windows ' + 'x'.repeat(n - 'Edge on Windows '.length);

test('a name too long to answer is answered with one that fits, and not with itself', () => {
  const refused = custom(70);
  assert.equal([...refused].length, 70);
  const name = ownName(refused, null, []);
  assert.ok(fitsName(name), `${name} is ${[...name].length} characters`);
  assert.notEqual(name, refused, 'the page would connect with the refused name and be refused again');
});

test('a name a suffix would push past the cap is answered with one that fits, and not with itself', () => {
  const refused = custom(63);
  assert.equal(fitsName(refused), true, 'the server takes this one; it is this page that has to give way');
  const name = ownName(refused, null, []);
  assert.ok(fitsName(name), `${name} is ${[...name].length} characters`);
  assert.notEqual(name, refused, 'the page would connect with the refused name and be refused again');
  assert.ok(name.startsWith('Edge on Windows'), 'rooted at the device it is about, not grown by a suffix');
});

test('a name at the cap is never answered with itself', () => {
  for (const n of [60, 61, 62, 63, 64]) {
    const refused = custom(n);
    const name = ownName(refused, null, []);
    assert.ok(fitsName(name), `${n}: ${name} is ${[...name].length} characters`);
    assert.notEqual(name, refused, `${n}: the answer is the refused name`);
  }
});
