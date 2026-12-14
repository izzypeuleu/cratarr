// Settings' rows of the server's runtime that the server decides (SCENARIOS-AN1 AN1.2): pure, so the tests take them.

/** What the Beat this! row reads of the runtime (lib/serverRuntime's `ServerRuntime`). */
type BeatThis = { beat_this: boolean; beat_this_refused?: string; from_env?: { beat_this?: boolean } };

/** Beat this!'s row: where the server says it never fits here (`beat_this_refused`), its words, and the switch off-limits unless it is
 *  on (it may still be switched off); else as before. The page decides nothing of the room: the server's word. */
export function beatThisRow(r: BeatThis): { line: string; disabled: boolean } {
  if (r.beat_this_refused) return { line: r.beat_this_refused, disabled: !r.beat_this };
  return { line: r.from_env?.beat_this ? 'Set by the environment until changed here' : 'About 650 MB while it hears', disabled: false };
}
