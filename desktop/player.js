// player.js: the app started with --player shows the full player over the page (the owner, 2026-12-17: the house's
// "show music" starts the app again with it; the running app shows its window and tells its page). The page opens the
// player when it hears 'open-player' (preload.js: CratarrDesktop.onOpenPlayer); a page from before ignores it.
'use strict';

/** Whether a start's arguments ask for the full player. */
const wantsPlayer = (argv) => argv.includes('--player');

/** Tells the page to open the full player: at once when it has loaded, else once it has (a first start, a reload), when
 *  its listener is there. No window yet: nothing. */
function openPlayer(contents) {
  if (!contents) return;
  if (contents.isLoading()) contents.once('did-finish-load', () => contents.send('open-player'));
  else contents.send('open-player');
}

module.exports = { wantsPlayer, openPlayer };
