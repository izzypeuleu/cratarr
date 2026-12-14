// A record's pending reads (SCENARIOS-RN2 RN2.3): what of it waits to be read, and why, as its entity sends them (`entity.pending`): its
// own reads' job's state, or MusicBrainz' round's. Each a line: what waits ("MusicBrainz works"), then how, in the jobs' one table's
// words (lib/activityRows WORDS: "Due at 14:05", "Paused for MusicBrainz until 14:05", "Background reading is paused"), a time said by
// the page's `when()`. Never a time the server didn't send. Pure.
import { say } from './activityRows';
import type { PendingRead } from './generated/PendingRead';

export type PendingLine = { key: string; name: string; line: string | null };

/** What waits: the record's own reads, or a round's part of it by its service. */
function nameOf(p: PendingRead): string {
  if (p.read === 'own') return "The record's sources";
  // Its files placed in Incoming and not read yet (the owner, 2026-12-07: "In Incoming, being read").
  if (p.read === 'files') return 'Its files';
  const name = [p.source, p.read].filter(Boolean).join(' ');
  return name.charAt(0).toUpperCase() + name.slice(1);
}

/** How it waits, where the server said a time only with that time. */
function howOf(p: PendingRead, when: (s: number) => string): string | null {
  switch (p.how) {
    case 'reading':
      return 'Reading';
    case 'due':
      return p.at != null ? say('due_at', { at: when(p.at) }) : null;
    case 'paused':
      if (p.at == null) return null;
      return p.source ? say('paused_for', { source: p.source, until: when(p.at) }) : say('paused_until', { until: when(p.at) });
    case 'background_off':
      return say('background_off');
  }
}

/** The record's pending reads, a line each, in the order sent; none where nothing waits. */
export function pendingLines(pending: PendingRead[] | undefined, when: (s: number) => string): PendingLine[] {
  return (pending ?? []).map((p) => ({ key: `${p.read}:${p.source ?? ''}`, name: nameOf(p), line: howOf(p, when) }));
}
