// The intake card's look (SCENARIOS-F53 F52b, the owner's staging look of 2026-11-20): an arrival's tracks as rows on one grid, each
// row's waveform its whole track scaled to its own row, each play button in one column, and the one snippet player the rest of the
// page uses (lib/SnippetRows' button, lib/SnippetStrip's waveform), its behaviour unchanged (each track once, from its middle). The
// rule is lib/waveStrip's and lib/intakeRows' (pure); the card is read for its grid and its parts. The built page at phone and
// desktop widths is its other half (a check of its own, in the page run's report).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const strip = await import('../src/lib/waveStrip.ts');
async function tryImport<T>(path: string): Promise<T | null> {
  try {
    return (await import(path)) as T;
  } catch {
    return null;
  }
}
const rows = await tryImport<typeof import('../src/lib/intakeRows.ts')>('../src/lib/intakeRows.ts');
const read = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

/** An arrival's four tracks: 2:10, 4:45, 7:30 and 12:02, their peaks (0..255) as the card sends them, one a second; each loud in its
 *  last tenth alone, so its end shows only where the whole track is drawn. */
const LENGTHS = [130, 285, 450, 722];
const peaksOf = (secs: number) => Array.from({ length: secs }, (_, i) => (i >= secs * 0.9 ? 255 : 8));

test("F52b: each row's waveform shows its whole track, scaled to its own row, at a phone's and a desktop's width", () => {
  assert.equal(typeof strip.stripHeights, 'function', "waveStrip.stripHeights: a strip's bars for its own width (SnippetStrip's rule)");
  assert.ok(rows, "lib/intakeRows.ts: the intake card's rows");
  for (const width of [312, 880]) {
    const n = strip.stripBarCount(width);
    assert.equal(n, Math.max(16, Math.min(512, Math.floor(width / 3))), `${width} px: SnippetStrip's 3 px a bar`);
    assert.equal(strip.BAR_PX, 3);
    for (const secs of LENGTHS) {
      const bars = strip.stripHeights(rows.peaksOf({ peaks: peaksOf(secs) })!, width);
      assert.equal(bars.length, n, `${secs} s at ${width} px: its row's own bars, never the longest's or the shortest's`);
      assert.ok(bars.at(-1)! > 0.9, `${secs} s at ${width} px: its end drawn (never cut short)`);
      assert.ok(bars[0] < 0.2, `${secs} s at ${width} px: from its start`);
    }
  }
  assert.equal(rows.peaksOf({ peaks: null }), null, 'no peaks: no waveform');
  assert.equal(rows.peaksOf({ peaks: [] }), null);
});

test("F52b: the row's play hears the track once, from its middle, as before", () => {
  assert.ok(rows, "lib/intakeRows.ts: the intake card's rows");
  // The middle snippet as the server says it (ms), SNIPPET_S long, cut at the track's end.
  assert.deepEqual(rows.middleOf({ length_ms: 285_000, snippets: { start: 0, middle: 132_500, end: 265_000 } }), { from: 132.5, to: 152.5 });
  assert.deepEqual(rows.middleOf({ length_ms: 140_000, snippets: { start: 0, middle: 125_000, end: 130_000 } }), { from: 125, to: 140 });
  assert.deepEqual(rows.middleOf({ length_ms: null, snippets: { start: 0, middle: 60_000, end: 0 } }), { from: 60, to: 80 });
});

test("F52b: the card's rows sit on one grid, each play button in one column, whatever the track's length or title", () => {
  const card = read('IntakeCard.svelte');
  const css = card.slice(card.indexOf('<style>'));
  assert.match(css, /\.tracks \{[^}]*display: grid;[^}]*grid-template-columns: [^;]+;/, "the list's one grid, its columns");
  assert.match(css, /li \{[^}]*grid-column: 1 \/ -1;[^}]*grid-template-columns: subgrid;/, "each row on the list's columns, not its own");
  assert.doesNotMatch(css, /li \{[^}]*grid-template-columns: (?!subgrid)/, 'no row with columns of its own');
});

test('F52b: its snippet player is the one the rest of the page uses, with its look and its controls; its behaviour unchanged', () => {
  const card = read('IntakeCard.svelte');
  assert.match(card, /import SnippetStrip from '\.\/SnippetStrip\.svelte'/, "the waveform as the player's strip draws it");
  assert.match(card, /<SnippetStrip track=\{heard\} bins=\{peaksOf\(t\)\} stretch=\{middleOf\(t\)\} playing=\{snippetAtOn\(heard, t\.snippets\.middle\)\} \/>/);
  assert.doesNotMatch(card, /<svg class="peaks"/, 'no waveform of its own');
  assert.match(card, /<button class="snip"[^>]*aria-pressed=\{snippetAtOn\(heard, t\.snippets\.middle\)\}/, "SnippetRows' button");
  assert.match(card, /<SnippetMark open=\{snippetAtOn\(heard, t\.snippets\.middle\)\} share=\{[^}]+\} \/>/, "SnippetRows' mark, at its size");
  assert.doesNotMatch(card, /<SnippetMark[^>]*size=/, 'no size of its own');
  assert.match(card, /onclick=\{\(\) => toggleSnippetAt\(heard, t\.snippets\.middle\)\}/, 'each track once, from its middle, as before');
  // One rule for a strip's bars: SnippetStrip draws by stripHeights, whoever gives its bins.
  const s = read('SnippetStrip.svelte');
  assert.match(s, /stripHeights\(bins, width\)/);
  assert.doesNotMatch(s, /Math\.floor\(width \/ 3\)/, 'the bar count in one place');
});
