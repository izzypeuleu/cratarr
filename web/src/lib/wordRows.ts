// A record's words under its title (decision 0097, "Shown"): one labelled row per kind it has, Genre, Style, Mood, Tag,
// in that order, each word a chip (a tap its crate, `crate:<kind>:<word>`; lib/WordRows draws them). The heading by its count
// (0.18.5, the owner 2026-12-02: "Genre", "Genres"); a crate's or another server's album's lists as rows alike (`listRows`). Read from the album view's `words`, the
// server's one store; shared/words.json's `expect.words` is what every reader sees (tests/words.test.ts). Pure.
import type { RecordWords, WordKind } from './api';

const NAMES: Record<WordKind, readonly [string, string]> = { genre: ['Genre', 'Genres'], style: ['Style', 'Styles'], mood: ['Mood', 'Moods'], tag: ['Tag', 'Tags'] };
/** A row's heading: its kind's name, one or several. */
export const rowLabel = (kind: WordKind, n: number) => NAMES[kind][n === 1 ? 0 : 1];
const ORDER: readonly WordKind[] = ['genre', 'style', 'mood', 'tag'];

export type WordRow = { kind: WordKind; label: string; words: string[] };

/** The record's rows: each kind it has a word of, in the decision's order, its words strongest first. */
export function wordRows(w: RecordWords | null | undefined): WordRow[] {
  return ORDER.flatMap((kind) => {
    const k = w?.kinds.find((x) => x.kind === kind);
    return k?.words.length ? [{ kind, label: rowLabel(kind, k.words.length), words: k.words.map((x) => x.word) }] : [];
  });
}

/** Lists of words by kind as rows (a crate's genres and styles, an album's elsewhere): each kind with any, in the order. */
export function listRows(lists: Partial<Record<WordKind, readonly string[] | null | undefined>>): WordRow[] {
  return ORDER.flatMap((kind) => {
    const words = lists[kind] ?? [];
    return words.length ? [{ kind, label: rowLabel(kind, words.length), words: [...words] }] : [];
  });
}
