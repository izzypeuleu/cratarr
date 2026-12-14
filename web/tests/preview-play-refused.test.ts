// CN4: a record not had's Play of its Bandcamp preview asks the server's preview (`previewBandcamp`), so a refusal ("None of its
// tracks can be heard on Bandcamp.") is the toast's words and in the log (LOG.2), never only "Could not start playing".
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

test("a record not had's preview Play asks the server's preview and shows its refusal", () => {
  const page = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  const play = page.slice(page.indexOf('async function playPreview('), page.indexOf('// A genre shows all its tracks'));
  assert.match(play, /await previewBandcamp\(page\)/);
  assert.doesNotMatch(play, /new Error\(/, 'no words of its own in place of the server\'s');
  assert.match(play, /toast\.fail\(e, 'Could not start playing'\)/);
});
