// SCENARIOS-RN2 RN2.3: a record's entity carries its pending reads (`entity.pending`, generated PendingRead): its own reads' job's state,
// or MusicBrainz' round's next time where the store says the round's set holds it. The page draws them on the record's sheet and its
// References, in the jobs' one table's words (lib/activityRows WORDS, shared/states.json), a time said by the page's `when()`, and
// never a time the server didn't send.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { PendingRead } from '../src/lib/generated/PendingRead';

const { pendingLines } = await import('../src/lib/pendingReads.ts');
const when = () => '14:05';
const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
const said = (p: PendingRead[]) => pendingLines(p, when).map((l) => [l.name, l.line]);

test("RN2.3: a record's pending reads, each in the jobs' words", () => {
  const rows: [string, PendingRead[], [string, string | null][]][] = [
    ['nothing waits', [], []],
    ['its own reads under way', [{ read: 'own', how: 'reading' }], [["The record's sources", 'Reading']]],
    ['its own reads on a held turn', [{ read: 'own', how: 'paused', source: 'MusicBrainz', at: 1 }], [["The record's sources", 'Paused for MusicBrainz until 14:05']]],
    [
      "in the works and types rounds' set, not reached",
      [
        { read: 'works', how: 'due', source: 'MusicBrainz', at: 1 },
        { read: 'types', how: 'due', source: 'MusicBrainz', at: 1 },
      ],
      [
        ['MusicBrainz works', 'Due at 14:05'],
        ['MusicBrainz types', 'Due at 14:05'],
      ],
    ],
    ['the round under way', [{ read: 'works', how: 'reading', source: 'MusicBrainz' }], [['MusicBrainz works', 'Reading']]],
    ["paused until a hold that ends after the round's time", [{ read: 'types', how: 'paused', source: 'MusicBrainz', at: 1 }], [['MusicBrainz types', 'Paused for MusicBrainz until 14:05']]],
    ['background reading paused: no time', [{ read: 'works', how: 'background_off', source: 'MusicBrainz' }], [['MusicBrainz works', 'Background reading is paused']]],
    ['due with no time sent: no time shown', [{ read: 'works', how: 'due', source: 'MusicBrainz' }], [['MusicBrainz works', null]]],
    ['paused with no end sent: no time shown', [{ read: 'own', how: 'paused', source: 'MusicBrainz' }], [["The record's sources", null]]],
  ];
  for (const [why, pending, lines] of rows) assert.deepEqual(said(pending), lines, why);
  assert.deepEqual(pendingLines(undefined, when), [], 'an entity without pending reads');
  assert.deepEqual(new Set(pendingLines([{ read: 'works', how: 'due', at: 1 }, { read: 'types', how: 'due', at: 1 }], when).map((l) => l.key)).size, 2, 'each its own key');
});

test("RN2.3: the record's sheet and its References draw the entity's pending reads", () => {
  assert.match(read('lib/sheet/Record.svelte'), /pendingLines\(e\.pending/, "the record's sheet, under its state line");
  assert.match(read('lib/RecordReferences.svelte'), /pendingLines\([\w.?]*\.pending/, 'References, beside the sources');
});

// The owner's Prism (2026-12-07: "In Incoming, being read"): a record's files placed in Incoming and not yet read are a pending read
// of their own, in the same words as the record's sources: "Its files · Reading".
test('a record whose files lie placed and unread says its files are being read', () => {
  const files = { read: 'files', how: 'reading' } as unknown as PendingRead;
  assert.deepEqual(pendingLines([files], () => ''), [{ key: 'files:', name: 'Its files', line: 'Reading' }]);
});
