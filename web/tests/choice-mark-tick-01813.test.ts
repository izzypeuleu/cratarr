// 0.18.13 (the owner 2026-12-07): in "Add to / remove from playlists" a ticked playlist's mark showed a stripe, not a tick. The
// grid's two-line clamp for a playlist's name (lib/PlaylistToggles) reached every span in its toggles, the mark's own span
// (lib/ChoiceMark) too: made a -webkit-box, its tick (a rotated corner drawn by `::after`) lay flat as a bar. The clamp names the
// label alone; nothing outside ChoiceMark styles every span of a toggle.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const LIB = fileURLToPath(new URL('../src/lib/', import.meta.url));
const read = (f: string) => readFileSync(join(LIB, f), 'utf8');
const style = (text: string) => text.split('<style>')[1]?.split('</style>')[0] ?? '';

test("no page's style reaches every span of a toggle, the mark's among them", () => {
  const reaching = readdirSync(LIB)
    .filter((f) => f.endsWith('.svelte') && f !== 'MenuEntry.svelte')
    .filter((f) => /:global\([^)]*\.toggle\s+span\s*\)/.test(style(read(f))));
  assert.deepEqual(reaching, [], 'a span rule outside the entry reaches its mark too');
});

test("the playlists' clamp names a toggle's label, which the entry marks", () => {
  assert.match(style(read('PlaylistToggles.svelte')), /:global\(\.toggle \.label\)\s*\{[^}]*line-clamp: 2/);
  assert.match(read('MenuEntry.svelte'), /<span class="label" class:badged=/);
  assert.match(read('ChoiceMark.svelte'), /<span class="mark"/, "the mark is a span of its own, never the label");
});
