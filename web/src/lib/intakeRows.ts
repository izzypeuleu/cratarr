// An intake card's track rows (SCENARIOS-F53 F52b): each row's waveform is its own track whole, drawn by the one snippet strip
// (lib/SnippetStrip, its bars by lib/waveStrip's stripHeights for the row's own width), and its play hears the track once, from its
// middle, as the server says it (behaviour unchanged since the owner's 2026-11-19: one play a track). Pure.
import { SNIPPET_S, type Stretch } from './snippet';

/** A row's waveform as the strip takes it: the card's peaks (0..255, from the track's start to its end); none without. */
export function peaksOf(t: { peaks?: readonly number[] | null }): Uint8Array | null {
  return t.peaks?.length ? Uint8Array.from(t.peaks) : null;
}

/** What a row's play hears (s): from its middle snippet's start, SNIPPET_S long, cut at the track's end where it is known. */
export function middleOf(t: { length_ms?: number | null; snippets: { middle: number } }): Stretch {
  const from = t.snippets.middle / 1000;
  const to = from + SNIPPET_S;
  return { from, to: t.length_ms ? Math.min(t.length_ms / 1000, to) : to };
}
