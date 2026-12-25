// hidden.check.js: run by Electron (hidden.test.js): a window as the app's (window.js' page settings, in the taskbar: a window
// out of it is never minimized as one), shown without focus, then hidden as the tray hides it, shown, then minimized. Prints what its page read each time, as one JSON line.
'use strict';

const { app, BrowserWindow } = require('electron');
const { WEB_PREFERENCES } = require('./window');

// The page: what it reads of its visibility, and how many frames it draws (a requestAnimationFrame loop, as the page's
// animations run).
const PAGE = `<!doctype html><title>hidden</title><script>
  window.frames_ = 0;
  const loop = () => { window.frames_++; requestAnimationFrame(loop); };
  requestAnimationFrame(loop);
</script>`;

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** Whether `win` says `event` within `ms`. */
const said = (win, event, ms) =>
  new Promise((resolve) => {
    const done = () => {
      clearTimeout(late);
      resolve(true);
    };
    const late = setTimeout(() => {
      win.off(event, done);
      resolve(false);
    }, ms);
    win.once(event, done);
  });

/** How long `win`'s page took to draw its next frame, in ms, or null when none came within `ms` (a slow machine maps and
 *  paints a window shown some while after it is asked: a CI runner, 2026-12-21, drew none in its first 800 ms). */
async function drawing(win, ms) {
  const start = Date.now();
  const first = await win.webContents.executeJavaScript('window.frames_');
  while (Date.now() - start < ms) {
    await wait(50);
    if ((await win.webContents.executeJavaScript('window.frames_')) > first) return Date.now() - start;
  }
  return null;
}

/** The page's state over `ms`: its visibility at the end, and the frames drawn meanwhile. */
async function over(win, ms) {
  const before = await win.webContents.executeJavaScript('window.frames_');
  await wait(ms);
  const [after, state] = await win.webContents.executeJavaScript('[window.frames_, document.visibilityState]');
  return { state, frames: after - before };
}

// Any of Chromium's own processes that ended meanwhile (the GPU's, a renderer): a window shown that never draws may be one
// (GitHub's runner, 2026-12-21: a first show drew nothing in 5 s, intermittently, where no other machine ever did).
const gone = [];
app.on('child-process-gone', (_event, d) => gone.push(`${d.type} ${d.reason} ${d.exitCode}`));

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 240, height: 160, show: false, webPreferences: { ...WEB_PREFERENCES } });
  win.webContents.on('render-process-gone', (_event, d) => gone.push(`renderer ${d.reason} ${d.exitCode}`));
  await win.loadURL(`data:text/html,${encodeURIComponent(PAGE)}`);
  // Shown when it draws, never after a fixed wait: then measured. The first show waits up to 30 s: the first frame of a
  // first launch waits on Chromium's GPU process, which starts cold on a fresh machine and under Xvfb fails its first start
  // and is started again in software (GitHub's runner, 2026-12-21: no frame within 5 s, now and then; others measured up
  // to 4.4 s, and over 10 s). Later shows find it running.
  win.showInactive();
  const drew = await drawing(win, 30_000);
  const shown = { ...(await over(win, 500)), after: drew };
  win.hide();
  await wait(300);
  const hidden = await over(win, 700);
  win.showInactive();
  await drawing(win, 5000);
  // Minimized when the window says so, never after a fixed wait: on X11 the window manager minimizes it some 300-500 ms after
  // it is asked (more when busy), and the window draws until then (the Studio's measure, 2026-12-21: from 'minimize' on, 0
  // frames). Then a moment for a frame already begun.
  const minimizing = said(win, 'minimize', 5000);
  const asked = Date.now();
  win.minimize();
  const done = await minimizing;
  const after = done ? Date.now() - asked : null;
  await wait(200);
  const minimized = { ...(await over(win, 700)), done, after };
  const gpu = app.getGPUFeatureStatus().gpu_compositing;
  process.stdout.write(`${JSON.stringify({ shown, hidden, minimized, gpu, gone })}\n`);
  app.exit(0);
});
