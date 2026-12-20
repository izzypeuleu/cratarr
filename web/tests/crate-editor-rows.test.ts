// DC1b.3's page halves (P/DC1b-3-REPORT.md "The [Page] halves"; SCENARIOS-DC1b CU20.1, CU20.3, CT2, LC8). Pure parts as tables, the
// rest read from the page's sources.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const rows = await import('../src/lib/crateRows.ts').catch(() => null);

test('CU20.1: the crate editor has library rows (SCENARIOS-DC1b CU20.1)', () => {
  assert.ok(rows, "lib/crateRows.ts: a crate's library rows, pure");
  const { libraryRows, turned } = rows!;
  const view = {
    sources: [
      {
        id: 'cratarr',
        status: { server_name: null },
        server_libraries: [
          { id: 'MUSIC', name: 'Music' },
          { id: 'IN', name: 'Incoming' },
          { id: 'OLD', name: 'Old rips' },
        ],
        libraries: [
          { id: 'MUSIC', kind: 'main' },
          { id: 'IN', kind: 'incoming' },
        ],
      },
      { id: 'jf', status: { server_name: 'Den' }, server_libraries: [{ id: 'X', name: 'Films' }], libraries: [{ id: 'X', kind: 'main' }] },
    ],
  };
  // The rows: the libraries the account sees on the crate's server, each by the switch's key, the control's chips' words.
  assert.deepEqual(libraryRows(view as never, 'cratarr'), [
    { key: 'cratarr/MUSIC', id: 'MUSIC', name: 'Music', use: 'main' },
    { key: 'cratarr/IN', id: 'IN', name: 'Incoming', use: 'incoming' },
  ]);
  // A new crate draws from everything (2026-11-07): none off; a row turned is the crate's own, never the account's switch.
  assert.deepEqual(turned([], 'cratarr/IN', false), ['cratarr/IN']);
  assert.deepEqual(turned(['cratarr/IN'], 'cratarr/IN', true), []);
  assert.deepEqual(turned(['cratarr/IN'], 'cratarr/IN', false), ['cratarr/IN'], 'once');

  const api = read('lib/api.ts');
  assert.match(api, /export const createCrate = \(name: string, conditions: Condition\[\], off: readonly string\[\]\) => post<[^>]*>\('\/api\/crates', \{ name, conditions, off \}\)/, 'POST saves its rows');
  assert.match(api, /body: JSON\.stringify\(\{ name, conditions, off, rev \}\)/, 'PUT saves its rows, with the rev its editor read (SCENARIOS-CS CS1)');
  assert.match(api, /export const getCrateAxes = \(source\?: string, without\?: string\[\], off: readonly string\[\] = \[\],/, 'the axes send off');
  assert.match(api, /for \(const k of off\) q\.append\('off', k\)/, '?without=…&off=…');
  assert.match(api, /JSON\.stringify\(\{ conditions, without: look\.without \?\? \[\], off: look\.off \?\? \[\]/, 'the preview sends {conditions, without, off}');
  assert.match(read('lib/crates.svelte.ts'), /export type CrateDraft = \{[^]*?\n  off: string\[\];\n[^]*?\n  rev\?: number;\n\};/, 'a draft keeps its rows, and the rev its editor read (SCENARIOS-CS CS3)');

  const editor = read('lib/CrateEditor.svelte');
  assert.match(editor, /off = \$bindable\(\[\]\)/);
  assert.match(editor, /<LibraryChip\b/, "the control's chips, the same component");
  assert.match(editor, /\[counted, hiddenLibraries\(\), off, prefs\.source \|\| undefined, \+\+asked\][\s\S]*getCrateAxes\(source, without, rowsOff, /);
  assert.match(editor, /\[profileOpen, JSON\.stringify\(conditions\), off, [^\]]*\][\s\S]*\{ without, off: rows, profile: true \}/);
  assert.match(read('lib/FilterSheet.svelte'), /<LibraryChip\b/, "the switch's chips are the same component");
  const results = read('lib/CrateResults.svelte');
  for (const call of results.match(/previewCrate\([^;]*?\{ without: [^}]*\}/g) ?? []) assert.match(call, /off/, `the preview counts the crate's rows: ${call}`);
  const pv = read('lib/PlaylistView.svelte');
  assert.match(pv, /saveOwnCrate\(b\.id, name, d\.conditions, d\.off, d\.rev\)/, 'saved with its rows and its rev (0.18.12: through lib/crates, the list reading it at once)');
  assert.match(read('lib/crates.svelte.ts'), /conditions: c\.conditions,\n  off: c\.off \?\? \[\],/, 'an edit opens on its saved rows');
  assert.match(pv, /crateDraft = draftOf\(c\)/, 'the draft from the crate as its editor read it (SCENARIOS-CS CS1)');
  assert.match(pv, /const kept = resumable\(b\.id, keptDraft\(b\.id\)\);/, 'a kept draft only with its rev (CS3)');
  assert.match(pv, /bind:off=\{crateDraft\.off\}/);
});

test("CU20.3: Home's two are ordinary crates on the page (SCENARIOS-DC1b CU20.3, T-DC1b-25)", () => {
  const crates = read('lib/crates.svelte.ts');
  assert.match(crates, /export const withoutFor = \(_id\?: string \| null\) => hiddenLibraries\(\);/, 'every crate narrowed by the switch');
  assert.doesNotMatch(crates, /homeCrate\(id \?\? null\) \? undefined/);
});

test("CT2: Download… takes the crate's list the server gives, no cap of the page's (SCENARIOS-DC1b CT2, T-DC1b-24)", () => {
  const api = read('lib/api.ts');
  assert.match(api, /export const offlineCrate = \(id: string, source\?: string, without\?: readonly string\[\]\) =>/);
  assert.match(api, /`\/api\/offline\/crates\/\$\{encodeURIComponent\(id\)\}/);
  const menu = read('lib/CrateMenu.svelte');
  assert.doesNotMatch(menu, /\bMOST\b|10_000|10000/, 'no cap of the page\'s own');
  assert.match(menu, /offlineCrate\(/);
  assert.match(menu, /kind: 'crate'/, "Export posts what: {kind: 'crate', …}");
});

test("LC8: an artist's profile asks with the switch (SCENARIOS-DC1b LC8)", () => {
  const pv = read('lib/PlaylistView.svelte');
  const profile = pv.match(/filterList\(at\.list, \[\], at\.source[^\n]*/)?.[0] ?? '';
  assert.ok(profile, "the profile's ask");
  assert.doesNotMatch(profile, /at\.list\.kind === 'crate' \? [^:]*: undefined/, 'never without the switch for an artist');
  assert.match(profile, /^filterList\(at\.list, \[\], at\.source, hiddenLibraries\(\)(, undefined, false, profileAsk\.next\(\))?\)/, 'every list the profile is of, with the switch its list follows (and its one ask, SCENARIOS-0181.10)');
});
