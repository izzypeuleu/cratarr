// 0.18.4: viewing a record's page is its open (RV12, RN2.2): the server begins what is due of it (its release's facts, its group's,
// Discogs' facts by its link), once while they are fresh, as jobs; never a GET. Through 0.18.3 only a record not had opened by its
// references was opened, so a library album's Discogs link waited for the scheduled pass (the owner 2026-12-02: "Why no label?
// Discogs is listed but not its label": al-1011's release 8003509 never read, ~1,460 such records).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { opensOnView } = await import('../src/lib/recordPage.ts');

test("a record of Cratarr's is opened as its page is viewed; nothing else is", () => {
  assert.equal(opensOnView('cratarr', 'al-1011'), true, 'a library album');
  assert.equal(opensOnView('cratarr', 'al-5'), true, 'a record not had, by its id');
  assert.equal(opensOnView('cratarr', 'undefined'), false, 'no id, no open');
  assert.equal(opensOnView('bandcamp', 'abc'), false, "a Bandcamp album's page: no record");
  assert.equal(opensOnView('jellyfin', 'x1'), false, "another server's album");
});

test('the page opens its record once per view, by its id, and reads again what the read learns', () => {
  const page = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  assert.match(page, /opensOnView\(a\.source, a\.id\)/);
  assert.match(page, /openRecordById\(a\.id\)/);
  const api = readFileSync(new URL('../src/lib/api.ts', import.meta.url), 'utf8');
  assert.match(api, /export const openRecordById = \(record: string\) =>\s*post<[^>]*>\('\/api\/records\/open', \{ record \}\)/);
});
