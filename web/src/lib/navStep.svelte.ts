// Navigation as one step, run (lib/navStep): a step begun at a tap is let go of when App's page and the panel show
// what is asked (App keeps `navPlace`; the panel's `shown` is lib/Hold's). Who lets go of what is said where it lives:
// the search's words (lib/globalSearch), the player over the page and a closed panel's layer (App).
import { untrack } from 'svelte';
import { arm, MOVE_MS, step, type Leave, type Pending, type Where } from './navStep';
import { panel } from './panel.svelte';
import { hrefOf, pageHere } from './addresses';

/** App's page as asked and as shown (lib/Hold), App's to keep; `layerHeld`: a closed panel's layer stays over the page
 *  until the page gone to shows. */
export const navPlace = $state({ page: '', shownPage: '', layerHeld: false });

const letGo: ((l: Leave) => void)[] = [];
/** What lets go of its part of a step, once it arrives. */
export const onArrival = (f: (l: Leave) => void) => void letGo.push(f);

let pending: Pending | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
const asked = (): Where => ({ page: navPlace.page, viewed: panel.viewed, hash: hrefOf(pageHere()) });
const shown = (): Where => ({ page: navPlace.shownPage, viewed: panel.shown });

function run() {
  if (!pending) return;
  const r = step(pending, asked(), shown(), Date.now());
  pending = r.pending;
  navPlace.layerHeld = !!pending?.leave.layer;
  if (!pending) clearTimeout(timer);
  if (r.apply) for (const f of letGo) f(r.apply);
}

/** A step: what it leaves let go of when where it goes shows. Called before the move (a tap's), or with `moved` after
 *  it (a page changed, back taken); `until`: the address it goes to, when it takes more than one move; `goes`: the panel
 *  it opens, where it says (a search's result): one showing already lets go within STILL_MS, nothing having moved. */
export function leaveOnArrival(leave: Leave, moved = false, until?: string, goes?: string) {
  pending = arm(pending, leave, untrack(asked), Date.now(), moved, until, goes);
  navPlace.layerHeld = !!pending.leave.layer;
  clearTimeout(timer);
  timer = setTimeout(() => untrack(run), MOVE_MS + 50);
  if (moved) untrack(run);
  else if (goes !== undefined) setTimeout(() => untrack(run), STILL_MS);
}
/** How soon a step that moved nothing (what it opens shows already: an album viewed under the player) lets the player
 *  go all the same. */
const STILL_MS = 150;
/** How long the player waits at most for what it opened to show: past it, it goes all the same (the owner, 2026-11-03:
 *  after Go to album the player did not even close). */
const PLAYER_MS = 1000;
/** From the player over the page: it closes once what was opened shows (it covered it meanwhile), at once where that
 *  shows already, and in any case within PLAYER_MS: a panel slow to say it shows (still reading, or one that cannot)
 *  never keeps the player over what it sent you to. */
export function leavePlayer() {
  leaveOnArrival({ player: true });
  const go = () => {
    if (pending?.leave.player) pending = { ...pending, leave: { ...pending.leave, player: false } };
    for (const f of letGo) f({ player: true });
  };
  setTimeout(() => {
    if (!pending || pending.to || !pending.leave.player) return;
    go();
  }, STILL_MS);
  setTimeout(go, PLAYER_MS);
}

if (typeof window !== 'undefined') {
  $effect.root(() => {
    $effect(() => {
      void [navPlace.page, navPlace.shownPage, panel.viewed, panel.shown];
      untrack(run);
    });
  });
}
