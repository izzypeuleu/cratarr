// A Bandcamp record's sheet queues as its card menu does (0.19.7, the owner, 2026-12-17, by question): Shuffle, Play next
// and Add to queue come from the server on a preview (shared/policy.json's row), each reading the preview's album view as
// its Play does, and the sheet hands that album's tracks to the player (lib/BandcampAlbumMenu's port().playTracks), never
// to playCollection, which knows no Bandcamp album.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (file: string) => readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const policy = JSON.parse(readFileSync(new URL('../../shared/policy.json', import.meta.url), 'utf8')) as {
  viewers: string[];
  rows: { state: string; action: string; answers: string[] }[];
};

test("the preview's queue row is in the policy table, the reading key's refused", () => {
  const row = policy.rows.find((r) => r.state === 'not had, Bandcamp page P7' && r.action === 'Shuffle, Play next, Add to queue');
  assert.ok(row, 'the row');
  assert.equal(row.answers[policy.viewers.indexOf('alice')], 'yes');
  assert.equal(row.answers[policy.viewers.indexOf('key')], 'no: right');
});

test("the sheet queues a preview's tracks on the player, as the card menu does", () => {
  const sheet = source('lib/sheet/Record.svelte');
  assert.match(sheet, /const album = previewAlbum\(a\);\s*if \(album\) \{\s*await port\(\)\.playTracks\(await previewTracks\(album\), how, title, BANDCAMP\);/,
    'a preview: its album\'s tracks, on whichever player the port holds');
  assert.match(sheet, /function previewAlbum\(a: ActionView\): string \| null \{/, "the preview's album, read from the action's address");
  assert.match(sheet, /const album = previewAlbum\(a\) \?\? /, 'Play reads it the same way');
});
