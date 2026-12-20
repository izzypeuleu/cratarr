// A crate by its titles (0.19.8; the owner, by question): "Record title" and "Track title", each starts with, contains, ends
// with or is exactly one text, the server's to match (case and accents aside). Typed in a crate's sentence ("records that
// start with Music For", "track title contains love"), read as such a condition and said back; on the Conditions tab a
// row of its own, asking nothing while its text is empty.
import { test } from 'node:test';
import assert from 'node:assert/strict';
await import('./with-matcher.ts');

const { readLine, chipOf, conditionsOf, chipsOf, sentenceOf } = await import('../src/lib/quickCrate.ts');
const { complete } = await import('../src/lib/filterRow.ts');

const nothing = async () => [];
const read = async (line: string) => (await readLine(line, nothing, 2026)).map((r) => ({ term: r.term, reading: r.readings[0] }));
const said = (parts: { text: string; tight?: boolean }[]) => parts.map((p, i) => (i && !p.tight ? ' ' : '') + p.text).join('');

test('typed: a record title or a track title, each of the four ways, the text as written', async () => {
  assert.deepEqual(await read('records that start with Music For'), [
    { term: 'Music For', reading: { kind: 'title', value: 'starts:Music For', label: 'Music For' } },
  ]);
  assert.deepEqual((await read('title ends with Live'))[0].reading, { kind: 'title', value: 'ends:Live', label: 'Live' });
  assert.deepEqual((await read('record title is exactly Blue Train'))[0].reading, { kind: 'title', value: 'is:Blue Train', label: 'Blue Train' });
  assert.deepEqual((await read('track title contains love'))[0].reading, { kind: 'track_title', value: 'contains:love', label: 'love' });
  assert.deepEqual((await read('tracks that start with Intro'))[0].reading, { kind: 'track_title', value: 'starts:Intro', label: 'Intro' });
});

test('typed: a title found by its verb, what it is about before it, quotes aside (the owner, 2026-12-20: "Fix in 0.19.9")', async () => {
  // 0.19.8 read the owner's "record titles starting with Music For" as five words. The verb (starts, begins, ends, contains,
  // is exactly, named, called) finds it; record(s), album(s), title(s), record title(s) before it make it a record's title,
  // track(s), track title(s), song(s) a track's, each maybe joined by that, whose, with or which; a bare verb a record's.
  const record = (text: string, how = 'starts') => [{ term: text, reading: { kind: 'title', value: `${how}:${text}`, label: text } }];
  for (const line of [
    'record titles starting with Music For',
    'record titles that start with Music For',
    'titles starting with Music For',
    'records with titles starting with Music For',
    'records whose title starts with Music For',
    'starts with Music For',
    'records starting with "Music For"',
    'records starting with Music For',
    'albums that start with Music For',
    'record title starting with Music For',
    'records beginning with Music For',
    'record title begins with Music For',
  ])
    assert.deepEqual(await read(line), record('Music For'), line);
  assert.deepEqual(await read('records named Blue Train'), record('Blue Train', 'is'));
  assert.deepEqual(await read('albums called “Blue Train”'), record('Blue Train', 'is'));
  const track = (how: string, text: string) => [{ term: text, reading: { kind: 'track_title', value: `${how}:${text}`, label: text } }];
  assert.deepEqual(await read('songs containing love'), track('contains', 'love'));
  assert.deepEqual(await read('track titles ending with Mix'), track('ends', 'Mix'));
  assert.deepEqual(await read('songs called Intro'), track('is', 'Intro'));
});

test("a title's chips are its own rows, the text as written; read back the same", () => {
  const chip = (kind: 'title' | 'track_title', how: string, text: string, not = false) => ({
    ...chipOf(text, [{ kind, value: `${how}:${text}`, label: text }])!,
    ...(not ? { not: true } : {}),
  });
  const rows = conditionsOf([chip('title', 'starts', 'Music For'), chip('track_title', 'contains', 'love'), chip('title', 'ends', 'Live', true)]);
  assert.deepEqual(rows, [
    { axis: 'title', not: false, value: { kind: 'text', how: 'starts', text: 'Music For' } },
    { axis: 'track_title', not: false, value: { kind: 'text', how: 'contains', text: 'love' } },
    { axis: 'title', not: true, value: { kind: 'text', how: 'ends', text: 'Live' } },
  ]);
  const back = chipsOf(rows);
  assert.deepEqual(back.rest, []);
  assert.deepEqual(
    back.chips.map((c) => [c.reading.kind, c.reading.value, !!c.not]),
    [
      ['title', 'starts:Music For', false],
      ['track_title', 'contains:love', false],
      ['title', 'ends:Live', true],
    ],
  );
  assert.equal(said(sentenceOf(back.chips)), 'Tracks whose title contains love from a record whose title starts with Music For, but not from a record whose title ends with Live');
});

test('a title row asks nothing while its text is empty', () => {
  const row = (text: string) => ({ axis: 'title', not: false, value: { kind: 'text', how: 'contains', text } }) as never;
  assert.equal(complete(row('')), false);
  assert.equal(complete(row('   ')), false);
  assert.equal(complete(row('Live')), true);
});
