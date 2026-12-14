// A playlist write's toast and its Undo (SCENARIOS-DC1b TK5; decision 0026): a track ticked into a playlist or out of it answers its
// Undo token, and the toast offers it (lib/undo withUndo), from a track's sheet, the player, or the outbox's replay of a tick made
// away from Cratarr. Pure.

/** The toast's words for a tick: "Added to Late." / "Taken out of Late." */
export const tickWords = (playlist: string, member: boolean) => (member ? `Added to ${playlist}.` : `Taken out of ${playlist}.`);

/** A track's tick as the outbox keeps it (`…/playlists/<id>?member=true`): its playlist and which way; none for any other change. */
function tickOf(path: string): { playlist: string; member: boolean } | null {
  const m = /\/playlists\/([^/?]+)\?member=(true|false)$/.exec(path);
  return m ? { playlist: decodeURIComponent(m[1]), member: m[2] === 'true' } : null;
}

/** A replayed tick's toast (TK5: the outbox's replay answers with its token, and the toast that follows offers its Undo): its words
 *  by the playlist's name as the answer lists it, and its token; none for another change, or an answer with no token. */
export function replayedTick(path: string, answer: unknown): { text: string; undo: string } | null {
  const t = tickOf(path);
  const a = answer as { undo?: string | null; playlists?: { id: string; name: string }[] } | null;
  if (!t || !a?.undo) return null;
  const name = a.playlists?.find((p) => p.id === t.playlist)?.name ?? 'the playlist';
  return { text: tickWords(name, t.member), undo: a.undo };
}
