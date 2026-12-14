// 0.19.4 (the owner, 2026-12-11, by question, on the tablet): while the full player covers the panel, the record view's Back and
// Close (z-index 3) showed through the player's see-through header, though taps went to the player's (Close looked dead). The view
// beneath is not drawn while covered: hidden, not only inert, kept as it was (its state and scroll) for when the player folds.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const app = readFileSync(new URL('../src/App.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('the panel beneath a covering player is not drawn, only kept', () => {
  assert.match(app, /<div class="under" class:covered=\{panelCovered\} inert=\{panelCovered \|\| undefined\} aria-hidden=\{panelCovered \|\| undefined\}>/);
  assert.match(app, /\.player-side \.under\.covered \{\s*visibility: hidden;\s*\}/, 'hidden, never display: none (its state and scroll kept)');
});
