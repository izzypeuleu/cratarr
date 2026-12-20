// tray.js: where a closed window goes (main.js): to the tray where the desktop shows the app's icon, still playing and
// still a player; else the app ends, so it is never hidden with no way back. GNOME as Debian ships it shows no tray: the
// icon Electron makes goes nowhere there.
'use strict';

const { execFile } = require('node:child_process');

/** dbus-send's question: whether a StatusNotifier host is registered on the session bus, a tray that shows apps' icons
 *  (KDE's, Cinnamon's, GNOME's with its AppIndicator extension). A tray of the older kind alone (XEmbed, as i3's bar) is
 *  not asked about: there closing ends the app too. */
const ASK = [
  '--session',
  '--print-reply',
  '--dest=org.kde.StatusNotifierWatcher',
  '/StatusNotifierWatcher',
  'org.freedesktop.DBus.Properties.Get',
  'string:org.kde.StatusNotifierWatcher',
  'string:IsStatusNotifierHostRegistered',
];

/** Whether the bus's answer (dbus-send's print-out) says a host is registered. */
const hostRegistered = (answer) => /\bvariant\s+boolean true\b/.test(String(answer ?? ''));

/** The session bus asked, for 2 s at most: no bus, no watcher, no dbus-send or no answer, no tray. */
function askBus() {
  return new Promise((resolve) => {
    execFile('dbus-send', ASK, { timeout: 2_000 }, (error, out) => resolve(!error && hostRegistered(out)));
  });
}

/** Whether the desktop shows the app's tray icon: on Windows and macOS always; on Linux where the session bus has a
 *  StatusNotifier host, asked at each close (a desktop may gain or lose one while the app runs). */
async function trayShown({ platform = process.platform, ask = askBus } = {}) {
  if (platform !== 'linux') return true;
  try {
    return await ask();
  } catch {
    return false;
  }
}

/** A close of the app's window: let through while the app quits; else held, its place kept, and the window hidden to
 *  the tray where one shows, the app ended where none does. A quit begun meanwhile has the last word. */
async function closeTo(event, { quitting, keep, hide, quit, shown = trayShown }) {
  if (quitting()) return;
  event.preventDefault();
  try {
    keep();
  } catch {
    /* kept the next time */
  }
  const yes = await shown();
  if (quitting()) return;
  if (yes) hide();
  else quit();
}

module.exports = { closeTo, hostRegistered, trayShown };
