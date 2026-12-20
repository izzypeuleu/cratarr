// The card's heart (0.19.6; the owner, by question, 2026-12-14): a text "♥" so far, thin beside the icons, it becomes the icon set's
// heart. On the cover it is drawn as the Play button is (lib/CoverPlay): a green circle, the accent's, with a dark heart; it stays a
// mark, on favourites only, not a button. In the rows it is the same icon filled in the accent colour at the text's size, no
// circle. Where on the cover it sits is not this test's (the order of the cover's chips, #9). Read from the sources (no layout
// here), as the card layout's tests read them. Red first.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (file: string) => readFileSync(new URL(`../../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
/** A component's styles. */
const style = (file: string) => source(file).match(/<style>([\s\S]*)<\/style>/)?.[1] ?? '';
/** The declarations of the rule for exactly `selector`, else null. */
const rule = (css: string, selector: string) =>
  css.match(new RegExp(`(?:^|\\n)\\s*${selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\{([^}]*)\\}`))?.[1] ?? null;
/** One declaration's value in a rule's declarations. */
const value = (decls: string | null, prop: string) => decls?.match(new RegExp(`(?:^|[\\s;])${prop}:\\s*([^;]+);`))?.[1].trim() ?? null;
/** `text` from `from` to the next `to`. */
const part = (text: string, from: string, to: string) => {
  const i = text.indexOf(from);
  assert.ok(i >= 0, `no ${from}`);
  const j = text.indexOf(to, i + from.length);
  return text.slice(i, j < 0 ? undefined : j);
};

test("in the rows the heart is the icon set's heart, filled in the accent colour at the text's size, with no circle", () => {
  const chip = source('CardChip.svelte');
  const heart = part(chip, "{:else if id === 'heart'}", '{:else if');
  assert.doesNotMatch(heart, /♥/, 'no text character');
  assert.match(heart, /\{#if isFavorite\(source, a\.id\)\}\{sep\}<span class="heart" role="img" aria-label="Favourite"><Icon name="heart" [^>]*\/><\/span>\{\/if\}/, 'favourites only');
  assert.match(chip, /import Icon from '\.\/Icon\.svelte';/);
  const css = style('CardChip.svelte');
  const box = rule(css, '.heart');
  assert.equal(value(box, 'color'), 'var(--accent-ink)');
  assert.equal(value(box, 'background'), null, 'no circle');
  assert.equal(value(box, 'border-radius'), null, 'no circle');
  const svg = rule(css, '.heart :global(svg)');
  assert.equal(value(svg, 'fill'), 'currentColor', 'filled');
  assert.equal(value(svg, 'width'), '1em', "the text's size");
  assert.equal(value(svg, 'height'), '1em', "the text's size");
});

test('on the cover it is drawn as Play is: the accent circle with a dark heart, its size and shadow; a mark on favourites only', () => {
  const shelf = source('AlbumShelf.svelte');
  const chips = part(shelf, '{#snippet coverChips(', '{/snippet}');
  assert.doesNotMatch(chips, /♥/, 'no text character');
  const heart = chips.match(/\{#if [^}]*isFavorite\(s\.id, a\.id\)\}(<span class="cover-heart"[^>]*>)<Icon name="heart" size=\{small \? 13 : 17\} \/><\/span>\{\/if\}/);
  assert.ok(heart, `the icon set's heart, as large as Play's icon, on favourites only: ${chips}`);
  assert.match(heart[1], /class:small/, 'small on a small cover, as Play is');
  assert.match(heart[1], /role="img" aria-label="Favourite"/, 'a mark: named, not a button');
  assert.match(source('CoverPlay.svelte'), /small \? 13 : 17/, "Play's icon the same size");

  const play = style('CoverPlay.svelte');
  const [ring, small] = [rule(play, '.cover-play'), rule(play, '.cover-play.small')];
  const css = style('AlbumShelf.svelte');
  const mark = rule(css, '.cover-heart');
  for (const prop of ['width', 'height', 'border-radius', 'background', 'color', 'box-shadow'])
    assert.equal(value(mark, prop), value(ring, prop), `${prop} as Play's`);
  assert.equal(value(mark, 'background'), 'var(--accent)', 'green');
  assert.equal(value(mark, 'color'), 'var(--accent-text)', 'dark');
  assert.equal(value(mark, 'pointer-events'), 'none', 'a tap goes to the cover under it');
  const smaller = rule(css, '.cover-heart.small');
  for (const prop of ['width', 'height']) assert.equal(value(smaller, prop), value(small, prop), `small: ${prop} as Play's`);
  assert.equal(value(rule(css, '.cover-heart :global(svg)'), 'fill'), 'currentColor', 'filled');
});
