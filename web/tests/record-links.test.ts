// SRC-5, the page's half (docs/reference/spec/outside-sources.md; the server's half is server/tests/link_sites.txt): a record's
// links are read from its own references alone, so the page keeps no map of its own from a release group or a name to an outside
// page, and a row's play mark plays the page its row says (the record's, or what the record it opens as will hold), never one the
// page worked out beside it. One rule, both halves.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SRC = fileURLToPath(new URL('../src/', import.meta.url));

/** Every .ts and .svelte file under src/, its comments out (a comment may name what the code may not do). */
function sources(dir = SRC): [string, string][] {
  const out: [string, string][] = [];
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) out.push(...sources(path));
    else if (/\.(ts|svelte)$/.test(name) && !/\.test\.ts$/.test(name)) {
      const text = readFileSync(path, 'utf8')
        .replace(/\r\n/g, '\n')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/<!--[\s\S]*?-->/g, '')
        .replace(/(^|[^:'"`])\/\/.*$/gm, '$1');
      out.push([path.slice(SRC.length), text]);
    }
  }
  return out;
}

// A map indexed by a release group, a title, an artist or a name, whose name says it holds pages, links or addresses.
const KEYED = /\b\w*(?:page|url|link|href)s?\w*\s*\[\s*[\w.]*(?:release_group|releaseGroup|title|artist|name)\s*\]/gi;

test('the page keeps no map from a release group or a name to an outside page', () => {
  const found: string[] = [];
  for (const [file, text] of sources()) {
    for (const m of text.matchAll(KEYED)) found.push(`${file}: ${m[0]}`);
  }
  assert.deepEqual(found, [], "a page worked out beside a record's references (SRC-5): read the row's or the record's own");
});

test("an artist's Not in your library row plays its own page alone", () => {
  const body = readFileSync(new URL('../src/lib/ArtistBody.svelte', import.meta.url), 'utf8');
  const line = body.split('\n').find((l) => /@const page = m\.bandcamp/.test(l));
  assert.ok(line, "the row's page is read from the row");
  assert.match(line!, /@const page = m\.bandcamp\s*\}/, `the row's page and nothing beside it: ${line!.trim()}`);
});

test("a card opened takes its page along, so its record holds what it showed", async () => {
  const { howToOpen } = await import('../src/lib/openRecord.ts');
  const PAGE = 'https://artist.bandcamp.com/album/when-can';
  const how = howToOpen({ release_group: '00000000-0000-4000-8000-000000000561', title: 'When Can', artist: 'Kite Theory', year: 2012, bandcamp: PAGE } as never);
  assert.ok(how && 'open' in how, 'opened as a record, by its group');
  assert.equal((how as { open: { bandcamp?: string } }).open.bandcamp, PAGE);
  const bare = howToOpen({ release_group: '00000000-0000-4000-8000-000000000561', title: 'When Can', artist: 'Kite Theory' } as never);
  assert.equal((bare as { open: { bandcamp?: string } }).open.bandcamp, undefined, 'no page, none sent');
});
