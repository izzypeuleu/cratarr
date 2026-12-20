// When a page reloads for a new build (0.19.9, the owner, by question: "Reload between tracks"). Pure: lib/update asks it.

/** How long after a touch or a key the page is left alone (s). */
export const IDLE_S = 30;

export type Moment = {
  /** The build the server serves (`main-<hash>.js`), none not known yet. */
  served: string | null;
  /** This page's own build. */
  own: string | null;
  /** The build this tab reloaded for already, if any: once for a build. */
  tried: string | null;
  /** The music plays in this page itself. */
  playsHere: boolean;
  /** It plays now (not paused). */
  playing: boolean;
  /** The stream has just gone on to the next track by itself. */
  atBoundary: boolean;
  /** Seconds since the last touch or key. */
  touchedAgoS: number;
  /** Something is being typed (a field has the focus). */
  typing: boolean;
};

/** Whether the page reloads now: a new build served, not tried yet; never while something is typed or touched in the last
 *  half minute; music this page plays itself only where a track ends and the next starts (Cratarr told first, it gives the
 *  queue back playing), else at once. */
export function reloadDue(m: Moment): boolean {
  if (!m.served || m.served === m.own || m.tried === m.served) return false;
  if (m.typing || m.touchedAgoS < IDLE_S) return false;
  return !(m.playsHere && m.playing) || m.atBoundary;
}

/** One look's steps (lib/update), in order. At a track change it decides on what it knows (the last look's build), never
 *  waiting on the network first, so its report says the next track at its start; elsewhere it looks first. Where a reload is
 *  due: marked (once for a build), Cratarr told where it goes on at a track change (a report that fails holds nothing), then
 *  reloaded. */
export async function stepOnce(
  atBoundary: boolean,
  s: { look: () => Promise<void>; due: () => boolean; mark: () => void; leave: () => Promise<void>; reload: () => void },
): Promise<void> {
  if (!atBoundary) await s.look();
  if (!s.due()) return;
  s.mark();
  if (atBoundary) await s.leave().catch(() => {});
  s.reload();
}
