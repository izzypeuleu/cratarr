// tray.test.js: where a closed window goes (tray.js, `npm test`): to the tray where the desktop shows one, still playing
// and still a player; else the app ends, so a playing app is never hidden with no way back.
'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');

/** tray.js, read in each test. */
const tray = () => require('./tray');

test("the bus's answer read: a StatusNotifier host registered, or none", () => {
  const { hostRegistered } = tray();
  const answer = (value) => `method return time=1797449995.9 sender=:1.2 -> destination=:1.3 serial=4 reply_serial=2\n   variant       boolean ${value}\n`;
  assert.equal(hostRegistered(answer('true')), true);
  assert.equal(hostRegistered(answer('false')), false);
  const unknown = 'Error org.freedesktop.DBus.Error.ServiceUnknown: The name org.kde.StatusNotifierWatcher was not provided by any .service files';
  for (const none of ['', undefined, unknown]) assert.equal(hostRegistered(none), false, String(none));
});

test('a tray shows on Windows and macOS always; on Linux where the session bus has a StatusNotifier host', async () => {
  const { trayShown } = tray();
  let asked = 0;
  const answers = (yes) => async () => {
    asked++;
    return yes;
  };
  assert.equal(await trayShown({ platform: 'win32', ask: answers(false) }), true);
  assert.equal(await trayShown({ platform: 'darwin', ask: answers(false) }), true);
  assert.equal(asked, 0, 'the bus not asked there');
  assert.equal(await trayShown({ platform: 'linux', ask: answers(true) }), true, 'KDE, Cinnamon, GNOME with its AppIndicator extension');
  assert.equal(await trayShown({ platform: 'linux', ask: answers(false) }), false, 'GNOME as Debian ships it: no tray');
  const silent = async () => {
    throw new Error('no session bus');
  };
  assert.equal(await trayShown({ platform: 'linux', ask: silent }), false, 'no answer: none');
});

// The audit of 2026-12-10 (desktop 13): the app makes a Tray everywhere, and closing hid the window wherever one was made;
// GNOME as Debian ships it shows no tray, so a playing app was hidden there with no way back but starting it again.
test('closed where a tray shows, the window hides there and the app plays on; where none shows, the app ends', async () => {
  const { closeTo } = tray();
  for (const shows of [true, false]) {
    const did = [];
    const steps = { keep: () => did.push('place kept'), hide: () => did.push('hidden'), quit: () => did.push('quit') };
    await closeTo({ preventDefault: () => did.push('held') }, { ...steps, quitting: () => false, shown: async () => shows });
    assert.deepEqual(did, ['held', 'place kept', shows ? 'hidden' : 'quit'], shows ? 'a tray' : 'no tray');
  }
});

test('closed while the app quits, the window closes; a quit begun meanwhile has the last word; a place not kept stops nothing', async () => {
  const { closeTo } = tray();
  const did = [];
  const event = { preventDefault: () => did.push('held') };
  const steps = { keep: () => did.push('place kept'), hide: () => did.push('hidden'), quit: () => did.push('quit') };
  await closeTo(event, { ...steps, quitting: () => true, shown: async () => true });
  assert.deepEqual(did, [], 'let through');
  let quitting = false;
  await closeTo(event, { ...steps, quitting: () => quitting, shown: async () => ((quitting = true), true) });
  assert.deepEqual(did, ['held', 'place kept'], 'neither hidden nor quit again');
  did.length = 0;
  const lost = () => {
    throw new Error('the window is gone');
  };
  await closeTo(event, { ...steps, keep: lost, quitting: () => false, shown: async () => true });
  assert.deepEqual(did, ['held', 'hidden']);
});

test("main.js's window closes by closeTo, never by whether a Tray object was made", () => {
  const main = fs.readFileSync(path.join(__dirname, 'main.js'), 'utf8');
  assert.match(main, /win\.on\('close', \(event\) =>\s+closeTo\(event, /);
  assert.doesNotMatch(main, /!quitting && tray\b/);
});
