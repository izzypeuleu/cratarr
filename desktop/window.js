// window.js: the page's window settings, one place for the app (main.js) and its tests (hidden.check.js).
'use strict';

/** The page's own settings (`webPreferences`, beside its preload and arguments): isolated, sandboxed, no Node, no
 *  spellcheck. Chromium's throttling of a page in the background left on (0.19.2): hidden to the tray or minimized, the
 *  page is hidden as in a browser and stops what it stops then; it still plays with its window closed (a page that is
 *  heard is not held back), its ramps on the audio clock (lib/localPlayer). */
const WEB_PREFERENCES = Object.freeze({
  contextIsolation: true,
  sandbox: true,
  nodeIntegration: false,
  backgroundThrottling: true,
  spellcheck: false,
});

module.exports = { WEB_PREFERENCES };
