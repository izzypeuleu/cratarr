// Car mode (Settings › This device; lib/prefs carMode): the player's glance's layout (lib/NowPlaying), and this page's
// screen held awake while it shows. A phone that sleeps drops its audio session, and in the car that reads as "nothing
// plays". The screen wake lock is asked for again whenever the page comes back (a lock is dropped when it hides), as
// lib/visuals/Visuals does for its full screen. A browser without it keeps its own way of staying awake.

/** Holds this page's screen awake; the returned function lets go. Where the browser cannot, nothing is held. */
export function holdScreen(): () => void {
  if (typeof navigator === 'undefined' || !('wakeLock' in navigator)) return () => {};
  let lock: WakeLockSentinel | null = null;
  let gone = false;
  const drop = () => {
    lock?.release().catch(() => {});
    lock = null;
  };
  const take = () => {
    if (gone || document.visibilityState !== 'visible') return;
    navigator.wakeLock.request('screen').then(
      (l) => {
        if (gone) void l.release().catch(() => {});
        else lock = l;
      },
      () => {},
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
