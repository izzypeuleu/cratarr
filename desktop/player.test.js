// player.test.js: the app started with --player shows the full player (player.js, `npm test`). The owner, 2026-12-17:
// the house's "show music" brings Cratarr to the front with the full player open over the page; the house starts the
// app again with --player, and the running app shows its window and tells its page.
'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');

/** player.js, read in each test. */
const player = () => require('./player');

/** A page's contents as Electron's: loading or not, what it was sent, and its one-time listeners. */
function contents(loading) {
  const sent = [];
  const once = {};
  return {
    sent,
    isLoading: () => loading,
    send: (channel) => sent.push(channel),
    once: (event, f) => (once[event] = f),
    finish() {
      loading = false;
      once['did-finish-load']?.();
    },
  };
}

test('--player asks for the full player; nothing else does', () => {
  const { wantsPlayer } = player();
  assert.equal(wantsPlayer(['/opt/Cratarr/cratarr', '--player']), true);
  assert.equal(wantsPlayer(['/opt/Cratarr/cratarr', '--hidden', '--player']), true);
  for (const argv of [['/opt/Cratarr/cratarr'], ['/opt/Cratarr/cratarr', '--hidden'], ['/opt/Cratarr/cratarr', '--players'], ['/opt/Cratarr/cratarr', '--player=no']])
    assert.equal(wantsPlayer(argv), false, argv.join(' '));
});

test('a loaded page is told at once, once', () => {
  const { openPlayer } = player();
  const page = contents(false);
  openPlayer(page);
  assert.deepEqual(page.sent, ['open-player']);
  page.finish();
  assert.deepEqual(page.sent, ['open-player'], 'not again at a later load');
});

test('a page still loading (the first start, a reload) is told once it has loaded, not before', () => {
  const { openPlayer } = player();
  const page = contents(true);
  openPlayer(page);
  assert.deepEqual(page.sent, [], 'its listener is not there yet');
  page.finish();
  assert.deepEqual(page.sent, ['open-player']);
});

test('no window yet: nothing is told and nothing breaks', () => {
  const { openPlayer } = player();
  assert.doesNotThrow(() => openPlayer(null));
  assert.doesNotThrow(() => openPlayer(undefined));
});

test("main.js: a second start shows the window and, with --player, the full player; so does a first start's", () => {
  const main = fs.readFileSync(path.join(__dirname, 'main.js'), 'utf8');
  assert.match(main, /require\('\.\/player'\)/);
  assert.match(main, /app\.on\('second-instance', \(_event, argv\) => \{\s+show\(\);\s+if \(wantsPlayer\(argv\)\) openPlayer\(win\?\.webContents\);/);
  assert.match(main, /if \(wantsPlayer\(process\.argv\)\) openPlayer\(win\.webContents\);/);
});

test("preload.js: the page hears 'open-player' by CratarrDesktop.onOpenPlayer, as it hears 'wake'", () => {
  const preload = fs.readFileSync(path.join(__dirname, 'preload.js'), 'utf8');
  assert.match(preload, /onOpenPlayer: \(f\) => ipcRenderer\.on\('open-player', \(\) => f\(\)\)/);
});
