// guard.js: where a page of the app's may go (decision 0078: Cratarr's own pages in a window of their own), set by main.js
// on every page the app shows, a popup's too: Cratarr's address and the setup page stay in the app, another site opens
// in the computer's browser, and nothing else loads, no file but the setup page.
'use strict';

const path = require('node:path');
const { fileURLToPath } = require('node:url');

/** The setup page's own file (main.js loads it from beside this one). */
const SETUP = path.join(__dirname, 'setup.html');

/** Whether `url` is on `origin` (the server's; null before one is chosen). */
function sameOrigin(url, origin) {
  try {
    return !!origin && new URL(url).origin === origin;
  } catch {
    return false;
  }
}

/** Whether `url` is the setup page, by its own address (a query or a hash aside): the one file of the app's, and the
 *  one page that may ask for the server. Its path is compared as a path, however Chromium has escaped it. */
function isSetup(url) {
  try {
    const u = new URL(url);
    return u.protocol === 'file:' && fileURLToPath(u) === SETUP;
  } catch {
    return false;
  }
}

/** Whether `url` is for the computer's browser: another site's page, or a mail address. */
const forBrowser = (url) => /^(https?|mailto):/i.test(url);

/** Sets on `contents` (a page's webContents) where its page may go. `origin`: the server's; `outside(url)`: opens a
 *  site's link in the computer's browser; `popup`: the window options of a popup of Cratarr's own (a link opened with
 *  target=_blank). */
function guard(contents, { origin, outside, popup }) {
  const elsewhere = (url) => forBrowser(url) && outside(url);
  contents.setWindowOpenHandler(({ url }) => {
    if (sameOrigin(url, origin)) return { action: 'allow', overrideBrowserWindowOptions: popup };
    elsewhere(url);
    return { action: 'deny' };
  });
  contents.on('will-navigate', (event, url) => {
    if (sameOrigin(url, origin) || isSetup(url)) return;
    event.preventDefault();
    elsewhere(url);
  });
}

module.exports = { guard, isSetup, sameOrigin };
