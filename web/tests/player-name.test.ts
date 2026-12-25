// This browser's name as a Play On player, and the numbers it is given (lib/playerName): a name that grows past what
// the server takes locks the page out for good (the owner's Safari on iOS, 2026-12-22: 45 characters after two accounts
// took the device, and every connect past 64 refused, an EventSource saying nothing of why).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { NAME_MOST, cutName, fitsName, freeFitting, freeName, ownName, rootName, unnumbered } = await import('../src/lib/playerName.ts');

const read = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8');
/** One function as the page writes it, from `function <name>(` to the line that closes it (the page's own are at column 0).
 *  The page itself cannot be imported here - its runes need Vite's compiler and a browser - so what it calls is read as it
 *  is written, as tests/typed-contract.test.ts reads its types. */
const fn = (src: string, name: string) => {
  const at = src.indexOf(`function ${name}(`);
  assert.ok(at >= 0, `${name} is in the page's module`);
  return src.slice(at, src.indexOf('\n}', at));
};

test('a name that grew to the limit is not grown past it', () => {
  // Built from NAME_MOST rather than from a literal, so renaming a fixture account can never quietly
  // shorten the input below the cap and leave this test asserting nothing (it did exactly that once).
  const account = 'rose';
  const base = 'Chrome on Mac';
  // Ends on the OTHER account on purpose: `ownName` only appends when the name does not already end
  // with the account, and the append is what pushes it past the cap.
  const padded = base + ` (${account}) (Marius)`.repeat(3) + ` (Marius)`;
  assert.ok([...padded].length > NAME_MOST, `the fixture is over the cap (${[...padded].length} > ${NAME_MOST}), so the trim is exercised`);
  assert.ok(!padded.endsWith(` (${account})`), 'so the account is actually appended');
  const grown = ownName(padded, account, []);
  assert.ok([...grown].length <= NAME_MOST, `${grown} is ${[...grown].length} characters`);
  assert.equal(rootName(grown), base);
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
  assert.equal(rootName('Safari on iOS (rose) (Marius) (rose) 2'), 'Safari on iOS');
});

test('an account added to a short name, as before', () => {
  assert.equal(ownName('Safari on iOS', 'rose', []), 'Safari on iOS (rose)');
});

test('a name the account already ends with is numbered, as before', () => {
  assert.equal(ownName('Safari on iOS (rose)', 'rose', [{ name: 'Safari on iOS (rose)' }]), 'Safari on iOS (rose) 2');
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

test('a stored name past the cap is cut on the way out, not healed by a refused connect', () => {
  const stored = custom(70);
  // The rule nameToUse's stored-name path is: the device's own name, the first free one that fits.
  const answered = freeFitting(rootName(stored), []);
  assert.ok(fitsName(answered), `${answered} is ${[...answered].length} characters`);
  // And it is that rule the page calls there: freeName answered this stored name at 70, uncut, and the page connected
  // with it and was refused on every try, an EventSource saying nothing of why.
  const nameToUse = fn(read('playOnTarget.svelte.ts'), 'nameToUse');
  assert.match(nameToUse, /freeFitting\(rootName\(prefs\.browserName\), playOn\.players\)/);
  assert.doesNotMatch(nameToUse, /freeName\(/, 'a stored name is never handed to the page as it is stored');
});

test('a second tab numbered off a 63-character name is given a name that fits', () => {
  const browser = custom(63);
  assert.ok(fitsName(browser), 'the server takes the browser name itself; it is the number that would not fit');
  const answered = freeFitting(browser, [{ name: browser }]);
  assert.ok(fitsName(answered), `${answered} is ${[...answered].length} characters`);
  assert.notEqual(answered, browser, 'the tab would ask for the name it cannot be');
  assert.ok(answered.startsWith('Edge on Windows'), 'rooted at the device it is about, not grown by a suffix');
  assert.equal([...freeName(browser, [{ name: browser }])].length, NAME_MOST + 1, 'freeName, which the tab site used, numbers it past the cap');
  // The page's own site: a tab takes its name out of the same fitting rule.
  const page = read('playOnTarget.svelte.ts');
  assert.match(page, /setTabName\(freeFitting\(prefs\.browserName, players\.filter\(\(p\) => p\.online\)\)\)/);
  assert.doesNotMatch(page, /setTabName\(freeName\(/, 'a second tab is never numbered past what the server takes');
});

test('a base with no name left in it is answered with a number, not a suffix of nothing', () => {
  for (const base of ['', '   ', '\t\n ']) {
    const answered = freeFitting(base, []);
    assert.ok(fitsName(answered), `${JSON.stringify(base)}: ${JSON.stringify(answered)} is not a name the server takes`);
    assert.ok(!/^\s/.test(answered), `${JSON.stringify(base)}: ${JSON.stringify(answered)} is a suffix of nothing`);
  }
  assert.equal(freeFitting('', []), '1', 'a number alone: a name the server takes, and no word invented for it');
  assert.equal(freeFitting('   ', [{ name: '1' }, { name: '2' }]), '3', 'counted on from the numbers that are taken');
});

/** nameToUse() as the page runs it: its own text, the pieces it names given to it. The page's module cannot be imported
 *  here (its runes need Vite's compiler and a browser), so the function is read as it is written and called with the same
 *  helpers: the guard order itself is tried, not a copy of it. `stored` is prefs.browserName as the page keeps it. */
function nameToUseWith(stored: string, desktop: { name: string } | null = null) {
  const text = fn(read('playOnTarget.svelte.ts'), 'nameToUse');
  const head = 'function nameToUse(): string {';
  assert.ok(text.startsWith(head), 'the page still writes nameToUse as a function that answers a string');
  const prefs = { browserName: stored };
  const body = new Function(
    'prefs', 'playOn', 'desktop', 'tabName', 'cutName', 'NAME_MOST', 'fitsName', 'freeFitting', 'rootName', 'unnumbered', 'defaultBrowserName',
    text.slice(head.length),
  );
  const answer: string = body(
    prefs, { players: [] }, desktop, { value: null },
    cutName, NAME_MOST, fitsName, freeFitting, rootName, unnumbered, () => 'Chrome on macOS',
  );
  return { answer, named: prefs.browserName };
}

// A page that has never been named keeps no name at all: prefs.svelte.ts has `browserName: ''` until one is given. An
// unset name is refused by the same rule that refuses a name past the cap (fitsName of it is false), so a heal that runs
// before the default is chosen answers it freeFitting's bare number, and a fresh install's browser is a player "1".
test('a page that has stored no name is the browser it is, not a player called "1"', () => {
  const fresh = nameToUseWith('');
  assert.notEqual(fresh.answer, '1', 'a fresh install was named by a number');
  assert.equal(fresh.answer, 'Chrome on macOS', 'the browser name it was, before either heal existed');
  assert.equal(fresh.named, 'Chrome on macOS', 'and that is the name it keeps');
  // The desktop app is the computer's own player, taken over by its name (the owner, 2026-10-29).
  assert.equal(nameToUseWith('', { name: 'Studio' }).answer, 'Studio');
});

test('a stored name of only whitespace is no name either, and is not answered "1"', () => {
  for (const blank of ['   ', '\t\n ']) {
    const page = nameToUseWith(blank);
    assert.notEqual(page.answer, '1', `${JSON.stringify(blank)} was named by a number`);
    assert.equal(page.answer, 'Chrome on macOS', `${JSON.stringify(blank)} is no name the page can keep`);
  }
});

test('a stored name past the cap is still healed through the fitting rule', () => {
  const page = nameToUseWith(custom(70));
  assert.ok(fitsName(page.answer), `${page.answer} is ${[...page.answer].length} characters`);
  assert.ok(page.answer.startsWith('Edge on Windows'), 'its own name, cut to fit, not replaced by a number');
});
