// Decision 0097's one reader test, the page's side: the record's words as the album view gives them (shared/words.json
// `expect.words`, the server's test checks its side against the same) shown as its rows, one per kind, in order.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const shared = JSON.parse(readFileSync(new URL('../../shared/words.json', import.meta.url), 'utf8'));
const { listRows, rowLabel, wordRows } = await import('../src/lib/wordRows.ts');

test("the record's rows are the shared fixture's words, a row per kind in the decision's order", () => {
  const rows = wordRows(shared.expect.words);
  const kinds = (shared.expect.words.kinds as { kind: string; words: { word: string }[] }[]).filter((k) => k.words.length);
  assert.deepEqual(
    rows.map((r) => r.kind),
    ['genre', 'style', 'mood', 'tag'].filter((k) => kinds.some((x) => x.kind === k)),
  );
  for (const r of rows) assert.deepEqual(r.words, kinds.find((k) => k.kind === r.kind)!.words.map((w) => w.word), r.kind);
  // 0.18.5 (the owner 2026-12-02: headings by the content): one word, its kind's name; several, its plural.
  assert.deepEqual(rows.map((r) => r.label), rows.map((r) => rowLabel(r.kind, r.words.length)));
});

test('a kind without words has no row; no words, no rows', () => {
  assert.deepEqual(wordRows({ kinds: [{ kind: 'mood', hand: false, words: [] }], tracks: [] }), []);
  assert.deepEqual(wordRows(undefined), []);
  assert.deepEqual(
    wordRows({ kinds: [{ kind: 'tag', hand: true, words: [{ word: 'x', sources: ['hand'] }] }, { kind: 'genre', hand: false, words: [{ word: 'Dub', sources: ['files'] }] }], tracks: [] }).map((r) => r.kind),
    ['genre', 'tag'],
  );
});

test("0.18.5: a row's heading by its count, and lists as rows in the decision's order", () => {
  assert.deepEqual([rowLabel('genre', 1), rowLabel('genre', 2), rowLabel('style', 1), rowLabel('style', 3), rowLabel('mood', 2), rowLabel('tag', 1), rowLabel('tag', 2)], [
    'Genre',
    'Genres',
    'Style',
    'Styles',
    'Moods',
    'Tag',
    'Tags',
  ]);
  assert.deepEqual(listRows({ style: ['Dub Techno', 'Deep House'], genre: ['Electronic'], mood: [], tag: null }), [
    { kind: 'genre', label: 'Genre', words: ['Electronic'] },
    { kind: 'style', label: 'Styles', words: ['Dub Techno', 'Deep House'] },
  ]);
  assert.deepEqual(listRows({}), []);
});

// The page's key as the server's (genres::key): both held to tests/fixtures/word-keys.json.
test("a word's key on the page is the server's", async () => {
  const { wordKey } = await import('../src/lib/search.ts');
  const rows: { word: string; key: string }[] = JSON.parse(readFileSync(new URL('./fixtures/word-keys.json', import.meta.url), 'utf8'));
  for (const r of rows) assert.equal(wordKey(r.word), r.key, r.word);
});

// One words block (0.18.5, the owner: "One block everywhere"): every page's header and About draw their words with
// lib/WordRows, each chip opening its word's crate; the panel's styles only where the header shows none.
test('every page draws its words with one block', () => {
  const src = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8');
  const block = src('WordRows.svelte');
  assert.match(block, /export const wordSubject = \(row: WordRow, w: string\) => `\$\{CRATE\}\$\{row\.kind\}:\$\{w\}`;/, "a word's crate");
  assert.match(block, /onclick=\{\(\) => openWord\(row, w\)\}/, 'a chip opens its crate');
  const page = src('PlaylistView.svelte');
  assert.match(page, /const headRows = \$derived\(recordWords \?\? listRows\(\{ genre: shownGenres, style: shownStyles \}\)\);/);
  assert.match(page, /<WordRows rows=\{headRows\}/);
  assert.doesNotMatch(page, /<p class="genres">\{#each shownGenres/, 'no genre line of its own');
  assert.match(page, /<ListProfile data=\{shownProfile\} windows=\{profileWindows\} styles=\{!headRows\.some\(\(r\) => r\.kind === 'style'\)\} \/>/);
});

// About's words (0.19): each row its own heading, each word About's own chip at Year's and Label's size and class, tapped and
// held as the header's are, so About reads as one list of facts; headers keep their compact rows.
test("About's words are its Year and Label chips", () => {
  const src = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8');
  const about = src('AlbumAbout.svelte');
  assert.doesNotMatch(about, /<WordRows/, "not the header's compact rows");
  assert.match(
    about,
    /\{#each wordsShown as row \(row\.kind\)\}<h3>\{row\.label\}<\/h3><p class="chips">\{#each row\.words as w \(w\)\}<button class="chip" onclick=\{\(\) => openWord\(row, w\)\} use:longpress=\{\(\) => \(menuOf = wordSubject\(row, w\)\)\}>\{w\}<\/button>\{\/each\}<\/p>\{\/each\}/,
  );
  assert.match(about, /import \{ openWord, wordSubject \} from '\.\/WordRows\.svelte';/, "the header's one tap and hold");
  assert.match(about, /<h3>Year<\/h3>\s*<p class="chips"><span class="chip">/, "Year's chip is the same class");
  assert.match(about, /\.chip \{[^}]*min-height: 32px;[^}]*padding: 0 12px;[^}]*border: 1px solid var\(--border\);/, 'at its size');
  assert.match(src('PlaylistView.svelte'), /<WordRows rows=\{headRows\}/, 'headers keep the compact rows');
});
