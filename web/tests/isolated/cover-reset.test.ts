// COU.11's Reset (SCENARIOS-COUPLING.md COU.11): "Undo gives back the cover shown before; Reset drops the choice, and the files'
// picture shows again". The server's `DELETE /api/albums/{source}/{album}/covers` drops it on the one path, answering the Answer
// whose `undo` Undo takes (DC1a.3b). Change cover offers Reset beside From an address and Upload cover. Red first: the page had
// no Reset.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';

const api = (await import('../../src/lib/api.ts')) as unknown as Record<string, unknown>;
const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });

test("Reset drops the record's chosen cover: one DELETE, its Answer's undo for Undo", async () => {
  const asked: string[] = [];
  (globalThis as { fetch: unknown }).fetch = async (path: string, init?: { method?: string }) => {
    asked.push(`${init?.method ?? 'GET'} ${path}`);
    return json(200, { result: null, undo: 'ch-7', rev: 4 });
  };
  const reset = api.resetAlbumCover as ((source: string, album: string) => Promise<unknown>) | undefined;
  assert.equal(typeof reset, 'function', 'api.resetAlbumCover');
  assert.deepEqual(await reset!('cratarr', 'al-42'), { result: null, undo: 'ch-7', rev: 4 });
  assert.deepEqual(asked, ['DELETE /api/albums/cratarr/al-42/covers']);
});

test("Change cover offers Reset, and its Undo gives back the cover shown before", () => {
  const sheet = readFileSync(new URL('../../src/lib/sheet/Record.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.ok(sheet.includes("{ icon: 'reset', label: 'Reset', onclick: resetCover },"), 'Reset in the sheet');
  assert.match(sheet, /const r = await resetAlbumCover\(OWN, rid\);\n\s*const after = \(\) => void refreshCover\(OWN, rid, albumCoverUrl\(OWN, rid\)\);\n\s*after\(\);\n\s*withUndo\(/);
});
