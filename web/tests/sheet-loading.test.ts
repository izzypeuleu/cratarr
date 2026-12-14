import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

// The one loading rule in a sheet (lib/loader). The sheets do not run here, so this reads them: a loader in one comes
// through lib/Asking, which times it and sizes it where it is, not a MarkLoader of its own, shown at once at a size typed in.
const lib = new URL('../src/lib/', import.meta.url);
const read = (path: string) => readFileSync(new URL(path, lib), 'utf8');
const svelte = (readdirSync(lib, { recursive: true }) as string[]).map((f) => f.replaceAll('\\', '/')).filter((f) => f.endsWith('.svelte'));

test('every wait goes through Asking or PageLoading, which say what it waits for (lib/waiting): no MarkLoader of its own anywhere else', () => {
  const own = svelte.filter((f) => /import MarkLoader/.test(read(f))).sort();
  assert.deepEqual(own, ['Asking.svelte', 'PageLoading.svelte']);
  assert.match(read('FilterSheet.svelte'), /\{#if countWait\.loader\}<Asking size=\{18\} now room="inline" \/>/, "the sign beside the filter's count");
  for (const f of ['Asking.svelte', 'PageLoading.svelte']) assert.match(read(f), /waitingFor\(\)/, f);
});

test("a sheet's steps have none either", () => {
  // TempoStep went with Adjust BPM (SCENARIOS-DC1b TK7).
  for (const step of ['PlaylistAbout.svelte', 'PlaylistsStep.svelte', 'WordsStep.svelte']) assert.doesNotMatch(read(step), /<MarkLoader/);
});

test('Asking is never larger than a loader where it is', () => {
  assert.match(read('Asking.svelte'), /most = loaderSizeIn\(el\)/);
  assert.match(read('Asking.svelte'), /<MarkLoader size=\{Math\.min\(size, most\)\} \{moving\} \/>/);
});

// What a list's place says before its answer: the wait, never its emptiness.
test("a track's menu opened on its playlists waits for them before it counts them", () => {
  assert.match(read('TrackMenu.svelte'), /\{#if listsWait\}\s*<Asking \/>\s*\{:else if onServer && track\}/);
});

test('a wait that failed ends: the loader is not there for ever', () => {
  assert.match(read('NotForSheet.svelte'), /\{:else if !unread\}\s*<Asking \/>/);
  assert.match(read('RecordEdit.svelte'), /wordsWait = \$derived\(albums\.length === 1 && !wordsRead && !wordsFailed\)/);
  assert.match(read('TrackMenu.svelte'), /listsWait = \$derived\(.*!other && !otherFailed\)/);
});
