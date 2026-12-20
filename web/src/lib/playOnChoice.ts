// What choosing where to play asks first (Play on, lib/OutputSheet). A player that plays already, chosen while music plays
// where this device plays now: "Take over" or "Don't take over" (2026-10-15: joining it). This device, chosen while it drives
// a player that plays: "Move music" or "Decouple music" (the owner, 2026-12-17: parting from it, the player playing on).
// Otherwise the music moves at once.

/** A player as the sheet sees it. */
export type Seen = { online: boolean; playing: boolean };

/** `move`: the music moves at once. `join`: asked whether to take over the player chosen, which plays already. `part`:
 *  asked whether to move the driven player's music here or to decouple it, that player playing on. */
export type Ask = 'move' | 'join' | 'part';

/** What choosing `output` (`local`, or `player:<name>`) asks first: `now` is where this device plays now, `there` the
 *  player chosen (none for `local`), `hasMusic` whether music plays (or waits, paused) where this device plays now, `driven`
 *  the player this device drives now (none while it plays here). */
export function asked(output: string, now: string, there: Seen | undefined, hasMusic: boolean, driven?: Seen): Ask {
  if (output === now) return 'move';
  if (output === 'local') return driven?.online && driven.playing ? 'part' : 'move';
  return there?.online && there.playing && hasMusic ? 'join' : 'move';
}
