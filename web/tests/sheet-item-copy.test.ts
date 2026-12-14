// 0.19.4 (the owner, 2026-12-11, a record's sheet from Requests on the tablet): "clicking on the top section of a sheet where a
// track or a record or an artist sits should copy it to clipboard. Some sheets have this, but apparently we do not have a
// singular path." Three sheets were given a text to copy by hand (lib/MenuSheet's `copy`: Discover's, a Bandcamp album's,
// a request's); every other sheet about one item copied nothing. One path: a sheet says what its item is (`item`: its title,
// and whom it is by), lib/itemCopy says what that copies, and every sheet about one item says it.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, posix } from 'node:path';
import { itemCopy } from '../src/lib/itemCopy.ts';

const SRC = fileURLToPath(new URL('../src/', import.meta.url));
const read = (f: string) => readFileSync(join(SRC, f), 'utf8').replace(/\r\n/g, '\n');
const svelte = (dir: string): string[] =>
  readdirSync(join(SRC, dir), { withFileTypes: true }).flatMap((d) =>
    d.isDirectory() ? svelte(posix.join(dir, d.name)) : d.name.endsWith('.svelte') ? [posix.join(dir, d.name)] : [],
  );
/** Each `<MenuSheet …>` opening tag in the page's source, with its file. */
const sheets = () =>
  svelte('.').flatMap((f) => {
    const s = read(f);
    const found: { f: string; tag: string }[] = [];
    for (let at = s.indexOf('<MenuSheet'); at >= 0; at = s.indexOf('<MenuSheet', at + 1)) {
      let depth = 0;
      let end = at;
      for (; end < s.length; end++) {
        const c = s[end];
        if (c === '{') depth++;
        else if (c === '}') depth--;
        else if (c === '>' && depth === 0) break;
      }
      found.push({ f, tag: s.slice(at, end + 1) });
    }
    return found;
  });
/** Sheets with an image that are no one item's: Play on's (a device and what it plays). */
const NOT_AN_ITEM = ['lib/OutputSheet.svelte'];

test('an item copies "By – Title", or its title where it is by no one', () => {
  assert.equal(itemCopy({ title: 'Qeei', by: 'Lone' }), 'Lone – Qeei', 'a record, a track, a work');
  assert.equal(itemCopy({ title: 'Ensemble Entendu' }), 'Ensemble Entendu', 'an artist, a label, a crate, a playlist');
  assert.equal(itemCopy({ title: 'Qeei', by: '' }), 'Qeei', 'by no one known');
  assert.equal(itemCopy({ title: '  ' }), null, 'nothing to copy');
  assert.equal(itemCopy(null), null, 'no item');
});

test('the head copies through one path: MenuSheet takes the item, never a text of its own', () => {
  const menu = read('lib/MenuSheet.svelte');
  assert.ok(menu.includes('itemCopy(item)'), 'MenuSheet copies what itemCopy says');
  assert.ok(!/\n\s*copy\?: string/.test(menu), 'no copy prop beside it');
  for (const { f, tag } of sheets()) assert.ok(!/\scopy=\{/.test(tag), `${f}: no text of its own`);
});

test('every sheet about one item says what it is', () => {
  const about = sheets().filter(({ f, tag }) => /\simages=\{(?!null\})/.test(tag) && !NOT_AN_ITEM.includes(f));
  assert.ok(about.length >= 15, `the item sheets found (${about.length})`);
  for (const { f, tag } of about) assert.ok(/\sitem=\{/.test(tag), `${f}: ${tag.slice(0, 80)}…`);
});
