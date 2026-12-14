// hidden.test.js: the page hidden when its window is (`npm test`): Electron runs hidden.check.js, a window with the
// app's own page settings, and says what its page read shown, hidden to the tray and minimized. It needs a display: on
// Linux without one, xvfb-run's.
'use strict';

const assert = require('node:assert/strict');
const { execFileSync, spawnSync } = require('node:child_process');
const path = require('node:path');
const test = require('node:test');

/** Whether `command` is on the PATH. */
const found = (command) => spawnSync('sh', ['-c', `command -v ${command}`]).status === 0;

/** How Electron is run: as it is where there is a display; on Linux without one (a CI runner), on a virtual one by
 *  xvfb-run, which must be there: a check skipped for want of a display would pass on nothing. */
function runner(electron) {
  if (process.platform !== 'linux' || process.env.DISPLAY || process.env.WAYLAND_DISPLAY) return [electron, []];
  if (!found('xvfb-run')) throw new Error('no display, and no xvfb-run to make one: install xvfb (apt install xvfb), or run with a display');
  return ['xvfb-run', ['-a', electron]];
}

/** What hidden.check.js's page read: `{ shown, hidden, minimized }`, each `{ state, frames }`. */
function read() {
  const [command, first] = runner(require('electron'));
  // As an app, never as Node (a test runner's own environment may say so).
  const env = { ...process.env };
  delete env.ELECTRON_RUN_AS_NODE;
  const out = execFileSync(command, [...first, path.join(__dirname, 'hidden.check.js')], { encoding: 'utf8', timeout: 60_000, env });
  return JSON.parse(out.trim().split('\n').at(-1));
}

// Whether a minimized window's page is hidden: so on Linux (this check's first green) and, by Electron's docs, on macOS.
// Electron on Windows keeps it visible and drawing (45.7.0 on Windows 11, 0.19.2's proof, 2026-12-10): neither the
// page's settings, Chromium's occlusion switch (--enable-features=CalculateNativeWinOcclusion) nor the content view
// hidden on 'minimize' changes it, the last leaving the page hidden once shown again. There the claim is only that a
// page read hidden draws nothing.
const MINIMIZED_HIDES = process.platform !== 'win32';

// 0.19.2 (the owner, 2026-12-10; seen 2026-12-07): hidden to the tray, the page still read "visible" and kept drawing,
// ~16 % CPU with music playing. Hidden, or minimized where the platform hides it, a page is hidden, its frames stopped,
// as in a browser.
test('hidden to the tray or minimized, the page is hidden and draws nothing; shown, it is visible and draws', () => {
  const { shown, hidden, minimized } = read();
  assert.equal(shown.state, 'visible');
  assert.ok(shown.frames > 0, `shown, it draws (${shown.frames} frames)`);
  assert.equal(hidden.state, 'hidden', 'hidden to the tray');
  assert.equal(hidden.frames, 0, 'hidden, no frame drawn');
  if (MINIMIZED_HIDES) assert.equal(minimized.state, 'hidden', 'minimized');
  if (minimized.state === 'hidden') assert.equal(minimized.frames, 0, 'minimized, no frame drawn');
});
