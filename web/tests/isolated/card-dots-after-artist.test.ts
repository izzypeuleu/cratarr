// #9 (0.19.6; the owner, 2026-12-14): the card editor's library dots placed after the artist showed nowhere. The artist line is a
// block of text, and a dot (CardChip's `<i class="dot">`) an inline box there, whose width and height take no effect: 0 px wide.
// Beside the title it is a flex row's item, so it showed. A dot keeps its size in a line of text now, and after the artist has
// room from the name and from the dot before it. Read from the sources (no layout here), as the card layout's tests read them.
// Red first.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (file: string) => readFileSync(new URL(`../../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
/** A component's styles. */
const style = (file: string) => source(file).match(/<style>([\s\S]*)<\/style>/)?.[1] ?? '';
/** The declarations of the rule for exactly `selector`, else null. */
const rule = (css: string, selector: string) =>
  css.match(new RegExp(`(?:^|\\n)\\s*${selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\{([^}]*)\\}`))?.[1] ?? null;

test('a library dot keeps its size in a line of text, as after the artist', () => {
  const dot = rule(style('CardChip.svelte'), '.dot');
  assert.ok(dot, 'CardChip draws its dots');
  assert.match(dot, /display:\s*inline-(block|flex|grid);/, 'a box of its own size: an inline <i> takes no width or height');
  assert.match(dot, /width:\s*8px;/);
  assert.match(dot, /height:\s*8px;/);
});

test('after the artist, each dot has room from the name and from the dot before it', () => {
  const chip = source('CardChip.svelte');
  const tag = chip.match(/<i class="dot"[^>]*>/)?.[0] ?? '';
  assert.match(tag, /class:after=\{place === 'artist'\}/, 'a dot after the artist says so');
  const after = rule(style('CardChip.svelte'), '.dot.after');
  assert.ok(after, 'its own rule');
  assert.match(after, /margin-left:\s*[1-9]\d*px;/);
});

test('the shelf puts the chips after the artist in both its artist lines, the row\'s and the tile\'s', () => {
  const shelf = source('AlbumShelf.svelte');
  assert.match(shelf, /<span class="artist">\{byline\(a\)\}\{@render artistChips\(s, a, here\)\}<\/span>/);
  assert.match(shelf, /<span class="line">\{byline\(a\)\}\{@render artistChips\(s, a, here\)\}<\/span>/);
  assert.match(shelf, /\{#each card\.artist as id \(id\)\}<CardChip \{id\} source=\{s\.id\} \{a\} place="artist"/);
});
