// #9 (0.19.6; the owner, by question, 2026-12-14: "Why do we need an order? The 5 zones are self explanatory"): the cover's chips
// were an ordered row the cover never followed. The cover gets its zones instead: its four corners and its middle, one chip each,
// holding only what acts on the record (the Play button, the heart). The middle draws a larger button; while it is filled, the
// corners keep what they hold, shown inactive in the editor and not drawn, back when the middle is emptied. A card not edited keeps
// today's places, Play in the upper right corner and the heart in the lower left, and so does a card kept as the old ordered row.
// The places read from the sources' rules as the cascade applies them (no layout here). Red first.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const c = (await import('../../src/lib/cardLayout.ts')) as typeof import('../../src/lib/cardLayout.ts') & Record<string, unknown>;
const source = (file: string) => readFileSync(new URL(`../../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
/** A component's styles. */
const style = (file: string) => source(file).match(/<style>([\s\S]*)<\/style>/)?.[1] ?? '';
/** `text` from `from` to the next `to`. */
const part = (text: string, from: string, to: string) => {
  const i = text.indexOf(from);
  assert.ok(i >= 0, `no ${from}`);
  const j = text.indexOf(to, i + from.length);
  return text.slice(i, j < 0 ? undefined : j);
};

/** What an element of `classes`, its `data-at` `at`, gets from `css`'s rules of one compound selector of classes and that attribute
 *  (none for the others): by the cascade, specificity first, then the source's order. A side not set is `auto`. */
function placed(css: string, classes: string[], at: string) {
  const rules = [...css.matchAll(/(?:^|\n)\s*([^{}\n]+?)\s*\{([^}]*)\}/g)].flatMap((m, i) => {
    const sel = m[1].match(/^((?:\.[\w-]+)+)(?:\[data-at='(\w+)'\])?$/);
    if (!sel) return [];
    const own = sel[1].split('.').filter(Boolean);
    if (!own.every((x) => classes.includes(x)) || (sel[2] !== undefined && sel[2] !== at)) return [];
    return [{ weight: own.length + (sel[2] === undefined ? 0 : 1), i, decls: m[2] }];
  });
  const got: Record<string, string> = { top: 'auto', right: 'auto', bottom: 'auto', left: 'auto', transform: 'none' };
  for (const r of rules.sort((x, y) => x.weight - y.weight || x.i - y.i))
    for (const d of r.decls.matchAll(/([\w-]+):\s*([^;]+);/g)) got[d[1]] = d[2].trim();
  return got;
}
const SIDES = ['top', 'right', 'bottom', 'left', 'transform', 'width', 'height'];
const where = (got: Record<string, string>) => Object.fromEntries(SIDES.map((s) => [s, got[s]]));

test("the cover's zones: its four corners and its middle, one chip each; a card not edited keeps Play in the upper right", () => {
  assert.deepEqual(c.SPOTS, ['upperLeft', 'upperRight', 'lowerLeft', 'lowerRight', 'middle']);
  assert.deepEqual(c.DEFAULTS.rows.cover, { upperRight: 'play' });
  assert.deepEqual(c.DEFAULTS.grid.cover, { upperRight: 'play' });
  const hearted = c.withZone(c.DEFAULTS.rows, 'rows', { cover: 'lowerLeft' }, ['heart']);
  assert.deepEqual(hearted.cover, { upperRight: 'play', lowerLeft: 'heart' }, 'the heart from the tray into the lower left');
  assert.ok(!c.tray(hearted).includes('heart'));
  assert.deepEqual(c.withZone(hearted, 'rows', { cover: 'upperLeft' }, ['heart']).cover, { upperRight: 'play', upperLeft: 'heart' }, 'moved');
  assert.deepEqual(c.withZone(c.DEFAULTS.rows, 'rows', { cover: 'middle' }, ['year']), c.DEFAULTS.rows, 'only what acts on the record');
  assert.equal(c.fits('rows', { cover: 'lowerRight' }, 'heart'), true);
  assert.equal(c.fits('grid', { cover: 'middle' }, 'play'), true);
  assert.equal(c.fits('rows', { cover: 'upperLeft' }, 'tracks'), false);
});

test('a chip dropped on a zone that holds one: the two change places, or the one there goes to the tray', () => {
  const hearted = c.withZone(c.DEFAULTS.rows, 'rows', { cover: 'lowerLeft' }, ['heart']);
  // The drop's list holds both, in either order: the one coming is the one not there yet.
  for (const ids of [['heart', 'play'], ['play', 'heart']])
    assert.deepEqual(c.withZone(hearted, 'rows', { cover: 'upperRight' }, ids).cover, { upperRight: 'heart', lowerLeft: 'play' }, `swapped: ${ids}`);
  const fromTray = c.withZone(c.DEFAULTS.rows, 'rows', { cover: 'upperRight' }, ['play', 'heart']);
  assert.deepEqual(fromTray.cover, { upperRight: 'heart' });
  assert.ok(c.tray(fromTray).includes('play'), 'Play to the tray, where the heart came from');
  const fromTitle = c.withZone({ ...c.DEFAULTS.rows, title: ['dots', 'heart'] }, 'rows', { cover: 'upperRight' }, ['heart', 'play']);
  assert.deepEqual([fromTitle.title, fromTitle.cover], [['dots'], { upperRight: 'heart' }], 'Play may not go beside the title');
  assert.ok(c.tray(fromTitle).includes('play'));
  const hidden = c.withZone(hearted, 'rows', 'tray', ['play']);
  assert.deepEqual(hidden.cover, { lowerLeft: 'heart' }, 'a zone emptied into the tray');
});

test("while the middle holds a chip the corners keep theirs, not drawn; they're back when it is emptied", () => {
  const card = c.withZone(c.withZone(c.DEFAULTS.rows, 'rows', { cover: 'lowerLeft' }, ['heart']), 'rows', { cover: 'middle' }, ['play']);
  assert.deepEqual(card.cover, { lowerLeft: 'heart', middle: 'play' }, 'the heart kept in its corner');
  const drawn = c.drawn as (cover: unknown) => [string, string][];
  assert.deepEqual(drawn(card.cover), [['middle', 'play']], 'the middle alone drawn');
  assert.deepEqual(drawn(c.withZone(card, 'rows', 'tray', ['play']).cover), [['lowerLeft', 'heart']], 'the corner back');
  assert.deepEqual(drawn({ lowerRight: 'heart', upperLeft: 'play' }), [['upperLeft', 'play'], ['lowerRight', 'heart']]);
});

test('a card kept as the old ordered row lands in today\'s places, whatever its order; one kept by zones is made sound', () => {
  for (const cover of [['heart', 'play'], ['play', 'heart']])
    assert.deepEqual(c.cardOf({ ...c.DEFAULTS.rows, cover }, 'rows').cover, { upperRight: 'play', lowerLeft: 'heart' }, `${cover}`);
  assert.deepEqual(c.cardOf({ ...c.DEFAULTS.grid, cover: ['heart'] }, 'grid').cover, { lowerLeft: 'heart' });
  assert.deepEqual(c.cardOf({ ...c.DEFAULTS.grid, cover: [] }, 'grid').cover, {}, 'an empty row: nothing on the cover');
  assert.deepEqual(
    c.cardOf({ ...c.DEFAULTS.rows, cover: { middle: 'heart', upperLeft: 'play', lowerRight: 'year', nowhere: 'play' } }, 'rows').cover,
    { middle: 'heart', upperLeft: 'play' },
    'only what acts on the record, in a zone there is',
  );
  assert.deepEqual(c.cardOf({ ...c.DEFAULTS.rows, cover: { upperLeft: 'play', upperRight: 'play' } }, 'rows').cover, { upperLeft: 'play' }, 'a chip once');
  assert.deepEqual(c.cardOf({ ...c.DEFAULTS.rows, title: ['heart'], cover: { lowerLeft: 'heart' } }, 'rows').cover, {}, 'a chip once');
});

test('the shelf draws each chip in its zone: Play and the heart in the same place at the same size, the middle larger', () => {
  const [play, shelf] = [style('CoverPlay.svelte'), style('AlbumShelf.svelte')];
  const corners: Record<string, Partial<Record<string, string>>> = {
    upperLeft: { top: '6px', left: '6px', right: 'auto', bottom: 'auto' },
    upperRight: { top: '6px', right: '6px', left: 'auto', bottom: 'auto' },
    lowerLeft: { bottom: '6px', left: '6px', top: 'auto', right: 'auto' },
    lowerRight: { bottom: '6px', right: '6px', top: 'auto', left: 'auto' },
  };
  for (const small of [false, true]) {
    const edge = small ? '3px' : '6px';
    for (const at of c.SPOTS as readonly string[]) {
      const button = placed(play, ['cover-play', ...(small ? ['small'] : [])], at);
      const mark = placed(shelf, ['cover-heart', ...(small ? ['small'] : [])], at);
      assert.deepEqual(where(mark), where(button), `the heart where Play would be: ${at}${small ? ', small' : ''}`);
      if (at === 'middle') {
        assert.deepEqual([button.top, button.left, button.transform], ['50%', '50%', 'translate(-50%, -50%)'], 'centred');
        const corner = placed(play, ['cover-play', ...(small ? ['small'] : [])], 'upperRight');
        assert.ok(parseFloat(button.width) > parseFloat(corner.width) && button.width === button.height, `larger: ${button.width}`);
      } else {
        const want = Object.fromEntries(Object.entries(corners[at]).map(([k, v]) => [k, v === '6px' ? edge : v]));
        for (const [side, v] of Object.entries(want)) assert.equal(button[side], v, `${at}${small ? ', small' : ''}: ${side}`);
        assert.equal(button.transform, 'none');
      }
    }
  }
});

test("the shelf draws what the card's zones hold, each told its zone; the editor shows the five, the corners inactive under a middle", () => {
  const shelf = source('AlbumShelf.svelte');
  const chips = part(shelf, '{#snippet coverChips(', '{/snippet}');
  assert.match(chips, /\{#each drawn\(chips\) as \[at, id\] \(at\)\}/, 'the drawn zones alone');
  assert.match(chips, /\{@render play\(s, a, small, at\)\}/);
  assert.match(chips, /<span class="cover-heart" class:small data-at=\{at\} /);
  assert.match(part(shelf, '{#snippet play(', '{/snippet}'), /<CoverPlay [^>]*\{at\}/);
  assert.match(shelf, /\{#snippet playCover\(s: ShelfSource, a: ListedAlbum, chips: CoverZones = \{ upperRight: 'play' \}\)\}/, "a list's cover: Play, upper right");
  const button = source('CoverPlay.svelte');
  assert.match(button, /at = 'upperRight',/, 'the upper right unless told');
  assert.match(button, /data-at=\{at\}/);

  const editor = source('CardEditor.svelte');
  assert.match(editor, /\{#each SPOTS as spot \(spot\)\}/);
  assert.match(editor, /zone\(\{ cover: spot \}\)/, 'each zone a drop target of its own');
  assert.match(editor, /class:inactive=\{spot !== 'middle' && !!card\.cover\.middle\}/);
  const css = style('CardEditor.svelte');
  const areas = Object.fromEntries((c.SPOTS as readonly string[]).map((s) => [s, placed(css, ['spot'], s)['grid-area']]));
  assert.deepEqual(areas, { upperLeft: '1 / 1', upperRight: '1 / 3', lowerLeft: '3 / 1', lowerRight: '3 / 3', middle: '2 / 2' });
  const dim = Number(placed(css, ['spot', 'inactive'], 'upperLeft').opacity);
  assert.ok(dim > 0 && dim < 1, `inactive: ${dim}`);
});
