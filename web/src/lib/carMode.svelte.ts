// Car mode (Settings › This device; lib/prefs carMode): the player's glance's layout (lib/NowPlaying), and this page's
// screen held awake while it shows. A phone that sleeps drops its audio session, and in the car that reads as "nothing
// plays". The screen wake lock is asked for again whenever the page comes back (a lock is dropped when it hides), as
// lib/visuals/Visuals does for its full screen. A browser without it keeps its own way of staying awake.

/** Holds this page's screen awake; the returned function lets go. Where the browser cannot, nothing is held. */
export function holdScreen(): () => void {
  if (typeof navigator === 'undefined' || !('wakeLock' in navigator)) return () => {};
  let lock: WakeLockSentinel | null = null;
  // A request is out and has not answered yet: asking again would leave the browser two locks and us one.
  let asked = false;
  let gone = false;
  const drop = () => {
    lock?.release().catch(() => {});
    lock = null;
  };
  const take = () => {
    // One at a time: nothing while the page is hidden, while a request is still out, or while a lock is held.
    if (gone || asked || lock || document.visibilityState !== 'visible') return;
    asked = true;
    navigator.wakeLock.request('screen').then(
      (l) => {
        asked = false;
        // The page may have hidden, or the effect may have let go, while the request was out. Read where the page is
        // now, not where it was when we asked: a lock held while the page is hidden is one nobody asked for, so it is
        // the browser's again at once rather than kept.
        if (gone || document.visibilityState !== 'visible') void l.release().catch(() => {});
        else lock = l;
      },
      () => {
        asked = false;
      },
    );
  };
  const onHide = () => (document.visibilityState === 'visible' ? take() : drop());
  take();
  document.addEventListener('visibilitychange', onHide);
  return () => {
    gone = true;
    document.removeEventListener('visibilitychange', onHide);
    drop();
  };
}
