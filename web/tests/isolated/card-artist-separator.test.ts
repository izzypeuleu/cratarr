// 0.19.6 (the owner, by question, 2026-12-14; a peer's find): a chip after the artist was drawn against the name, "Glass Harbour2019"
// read as one word. Each chip after the artist has " · " before it now, as "playing" always had; one that draws nothing for a record
// draws no " · " either. Beside the title and on a line of its own, nothing changes. Read from the source (no layout here), as the
// card layout's tests read it: each chip's drawing, branch by branch. Red first.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const c = (await import('../../src/lib/cardLayout.ts')) as typeof import('../../src/lib/cardLayout.ts');
const chip = readFileSync(new URL('../../src/lib/CardChip.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
/** The markup after the script, before the styles. */
const markup = chip.slice(chip.indexOf('</script>'), chip.indexOf('<style>'));
/** Each chip's drawing: its branch of the markup, from its `id === '…'` to the next. */
const branches = Object.fromEntries(
  [...markup.matchAll(/\{[#:](?:else )?if id === '(\w+)'\}([\s\S]*?)(?=\{:else if id === |\{\/if\}\s*$)/g)].map((m) => [m[1], m[2].trim()]),
);

test("after the artist the separator is \" · \"; beside the title and on a line, none", () => {
  assert.match(chip, /const sep = \$derived\(place === 'artist' \? ' · ' : ''\);/);
});

test('each chip after the artist draws " · " before what it draws, and nothing where it draws nothing', () => {
  const drawn = c.CHIPS.filter((id) => id !== 'play');
  assert.deepEqual(Object.keys(branches).sort(), [...drawn].sort(), 'a drawing for every chip but Play (the shelf draws it, on the cover)');
  // Where a chip may draw nothing, the separator is inside the same condition as what it draws.
  const shapes: Record<string, RegExp> = {
    dots: /^\{#if dots\.length\}\{sep\}\{\/if\}\{#each dots as dot/,
    year: /^\{#if a\.year\}\{sep\}<span /,
    playing: /^\{#if here\}<span class="now">\{sep\}playing<\/span>\{\/if\}$/,
    heart: /^\{#if isFavorite\(source, a\.id\)\}\{sep\}<span class="heart"/,
    tracks: /^\{sep\}<span>/,
    quality: /^\{sep\}<span /,
    added: /^\{#if used\}\{sep\}<span>\{used\}<\/span>\{:else if a\.added\}\{sep\}<span>/,
    genres: /^\{#if a\.tags\.length\}\{sep\}\{\/if\}\{#each a\.tags as t/,
    length: /^\{#if a\.duration_secs\}\{sep\}<span>/,
    type: /^\{#if a\.type\}\{sep\}<span>/,
    plays: /^\{#if use\?\.plays\}\{sep\}<span>/,
    lastPlayed: /^\{#if use\?\.played\}\{sep\}<span>/,
    rating: /^\{#if use\?\.rating\}\{sep\}<span>/,
  };
  for (const id of drawn) assert.match(branches[id], shapes[id], `${id}: ${branches[id]}`);
  assert.doesNotMatch(markup, /' · playing'/, '"playing" has the one separator too, not its own');
});
