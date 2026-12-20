// guard.test.js: where a page of the app's may go (guard.js, `npm test`), and that every page the app shows keeps to it
// (main.js): Cratarr's address and the setup page stay in the app, another site opens in the computer's browser, and
// nothing else loads.
'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const { pathToFileURL } = require('node:url');
const { guard, isSetup } = require('./guard');

const ORIGIN = 'https://cratarr.example.org';
const SETUP = pathToFileURL(path.join(__dirname, 'setup.html')).href;
const POPUP = { autoHideMenuBar: true };
const read = (name) => fs.readFileSync(path.join(__dirname, name), 'utf8');

/** A page's webContents as guard() sets it, with what its handlers answer; and what went to the browser. */
function page() {
  const handlers = {};
  let opener = null;
  const outside = [];
  const contents = { on: (name, f) => (handlers[name] = f), setWindowOpenHandler: (f) => (opener = f) };
  guard(contents, { origin: ORIGIN, outside: (url) => outside.push(url), popup: POPUP });
  return {
    outside,
    /** Whether the page may go to `url` (will-navigate not stopped). */
    goes(url) {
      let stopped = false;
      handlers['will-navigate']({ preventDefault: () => (stopped = true) }, url);
      return !stopped;
    },
    opens: (url) => opener({ url }),
  };
}

test("a page goes to Cratarr's address and to the setup page; another site opens in the browser; nothing else loads", () => {
  const p = page();
  assert.ok(p.goes(`${ORIGIN}/library`), "Cratarr's address");
  assert.ok(p.goes(SETUP), 'the setup page');
  assert.ok(!p.goes('https://artist.example/'), 'another site: not in the app');
  assert.deepEqual(p.outside, ['https://artist.example/'], 'but in the browser');
  const anyFile = ['file:///etc/passwd', pathToFileURL(path.join(__dirname, 'main.js')).href, 'file:///home/someone/page.html'];
  for (const url of [...anyFile, 'javascript:alert(1)', 'data:text/html,<p>hi']) assert.ok(!p.goes(url), `${url}: nowhere`);
  assert.deepEqual(p.outside, ['https://artist.example/'], 'and none of those in the browser');
});

test("a popup of Cratarr's own opens as the app's window; any other is denied, a site's opened in the browser", () => {
  const p = page();
  assert.deepEqual(p.opens(`${ORIGIN}/about`), { action: 'allow', overrideBrowserWindowOptions: POPUP });
  assert.deepEqual(p.opens('https://artist.example/'), { action: 'deny' });
  assert.deepEqual(p.opens(SETUP), { action: 'deny' }, 'the setup page opens in the one window, never as a popup');
  assert.deepEqual(p.outside, ['https://artist.example/']);
});

// The audit of 2026-12-10 (desktop 12): the guards were set on the main window alone, so a popup of Cratarr's own (a
// link opened with target=_blank) followed any link to any site inside the app, the preload, with the computer's name,
// carried along; and any file was let in by its scheme, where only the setup page is the app's.
test("every page the app shows gets the guards, a popup's too: set as each page's contents are made", () => {
  const main = read('main.js');
  assert.match(main, /app\.on\('web-contents-created', \(_event, contents\) => guard\(contents, /, "every page's contents");
  assert.equal(main.match(/\bguard\(/g).length, 1, 'set there alone, never on one window');
});

test('the setup page by its own file, however its address is escaped, its query and hash aside; no other file, no host', () => {
  for (const url of [SETUP, `${SETUP}?again=1#top`, SETUP.replace('setup.html', 'setup%2Ehtml')]) assert.ok(isSetup(url), url);
  const elsewhere = ['file://files.example' + new URL(SETUP).pathname, SETUP.replace('setup.html', 'main.js'), `${ORIGIN}/setup.html`];
  for (const url of [...elsewhere, 'file:///etc/passwd', '', undefined]) assert.ok(!isSetup(url), String(url));
});

test('the setup page is known by its own address, never by its scheme: no other file opens, and none may ask for the server', () => {
  for (const name of ['main.js', 'guard.js']) assert.doesNotMatch(read(name), /startsWith\('file:'\)/, name);
  assert.match(read('main.js'), /const fromSetup = \(event\) => isSetup\(event\.senderFrame\?\.url\)/);
});
