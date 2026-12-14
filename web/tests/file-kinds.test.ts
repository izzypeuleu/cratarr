// The Files part lists every kind of file problem the server sends (FileProblemKind, generated): a kind the server adds
// without its list here fails, as bad_seektable did.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { FILE_KINDS } = await import('../src/lib/fileKinds.ts');
const generated = readFileSync(new URL('../src/lib/generated/FileProblemKind.ts', import.meta.url), 'utf8');
const union = generated.match(/export type FileProblemKind = ([^;]+);/)?.[1] ?? '';
const kinds = [...union.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);

test('the generated union names the kinds', () => {
  assert.ok(kinds.length > 0, union);
});

test('the Files part lists every kind of file problem, in the server\'s order', () => {
  assert.deepEqual(
    FILE_KINDS.map((k: { kind: string }) => k.kind),
    kinds,
  );
});
