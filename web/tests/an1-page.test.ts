// AN1's page halves (SCENARIOS-AN1 AN1.2, AN1.6; P/AMENDMENTS 2026-11-26 01:55): Activity says what a paced read waits for and until
// when as the runner's `Row::words` does (a hold of its own with a time, said as one: `waits_until`), one row per reason; the pace's
// gate shows the library's tag reads as their own row (`library:<n>`, no job of their own); Settings' Beat this! switch is
// off-limits where the server says it never fits (`beat_this_refused`), its words the server's.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { activityItem, lineOf } = await import('../src/lib/activityRows.ts');
const rows = await import('../src/lib/runtimeRows.ts').catch(() => null);
const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const when = () => '14:05';

test('AN1.6: a paced wait says its reason, and until when only where the rule gave a time, one row per reason', () => {
  const between = { id: 'job:1', kind: 'analysis', state: 'waiting', what: 'Analysis', started: 0 } as const;
  const reasons: [{ what: string; until?: number | null; source?: string | null }, string][] = [
    [{ what: 'Waits for its pace', until: 1 }, 'Analysis · Waits for its pace until 14:05'],
    [{ what: 'Waits for requests' }, 'Analysis · Waits for requests'],
    [{ what: 'Waits for the disks' }, 'Analysis · Waits for the disks'],
    [{ what: 'Waits for memory' }, 'Analysis · Waits for memory'],
    // A source's pause says only until when, its source named (RN2.4): unchanged.
    [{ what: '', until: 1, source: 'MusicBrainz' }, 'Analysis · Paused for MusicBrainz until 14:05'],
    [{ what: '', until: 1 }, 'Analysis · Paused until 14:05'],
  ];
  for (const [waits, said] of reasons) assert.equal(lineOf({ ...between, waits }, when), said, waits.what || 'a pause');
  assert.equal(activityItem({ ...between, waits: { what: 'Waits for its pace', until: 1 } }, when).line, 'Waits for its pace until 14:05');
});

test("AN1.6: the gate's library row, the library's tag reads with no job of their own", () => {
  const reading = { id: 'library:0', kind: 'library', state: 'running', what: 'Reading tags', started: 0 } as const;
  const held = { id: 'library:1', kind: 'library', state: 'waiting', what: 'Reading tags', waits: { what: 'Waits for its pace', until: 1 }, started: 0 } as const;
  const r = activityItem(reading, when);
  assert.deepEqual([r.key, r.name, r.line, r.waiting], ['library:0', 'Reading tags', null, false], 'reading: its row');
  const h = activityItem(held, when);
  assert.deepEqual([h.key, h.name, h.line, h.waiting], ['library:1', 'Reading tags', 'Waits for its pace until 14:05', true], 'held by its pace');
  assert.equal(lineOf(held, when), 'Reading tags · Waits for its pace until 14:05', 'as the server says it');
});

test("AN1.2: Beat this! is off-limits where it can never fit, in the server's words", () => {
  assert.ok(rows, 'lib/runtimeRows.ts: the Beat this! row, pure');
  const { beatThisRow } = rows!;
  const never = 'Beat this! needs more memory than this server has.';
  assert.deepEqual(beatThisRow({ beat_this: false, beat_this_refused: never }), { line: never, disabled: true }, 'refused: off-limits, says why');
  assert.deepEqual(beatThisRow({ beat_this: true, beat_this_refused: never }), { line: never, disabled: false }, 'on from before: it may still be switched off');
  assert.deepEqual(beatThisRow({ beat_this: false }), { line: 'About 650 MB while it hears', disabled: false });
  assert.deepEqual(beatThisRow({ beat_this: true, from_env: { beat_this: true } }), { line: 'Set by the environment until changed here', disabled: false });
  assert.match(read('lib/serverRuntime.svelte.ts'), /beat_this_refused\?: string/);
  assert.match(read('lib/settings/LibrariesPart.svelte'), /beatThisRow\(r\)/);
});
