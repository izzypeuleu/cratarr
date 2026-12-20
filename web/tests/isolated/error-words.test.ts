// What a failure says on screen (docs/ui-conventions.md → Feedback: "Errors say what failed in plain words, never a bare
// status code"; the repository audit of 2026-12-10, item 7, put in 0.19.6 by the owner): words written for the user, the
// server's, another service's or the page's own, else the caller's words for what failed. A bare status ("Server returned
// 500"), a request held back ("Asked too often") and a script's error ("Failed to fetch", "Cannot read properties of null")
// never reach the screen; a log line keeps them whole. Red first: about ninety places showed an error's own message, whatever
// it was, and the toast gave the page's own words its fallback.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, posix } from 'node:path';
import '../harness/pageGlobals.ts';

const { ApiError, UNREACHED } = await import('../../src/lib/api.ts');
const { toast } = await import('../../src/lib/toast.svelte.ts');
const { ServerError } = await import('../../src/lib/servers/server.ts');
const { ScrobbleError } = await import('../../src/lib/scrobbleDevice.ts');
const rule = await import('../../src/lib/said.ts').catch(() => null);

const SRC = fileURLToPath(new URL('../../src/', import.meta.url));
const sources = (dir: string): string[] =>
  readdirSync(join(SRC, dir), { withFileTypes: true }).flatMap((d) =>
    d.isDirectory() ? sources(posix.join(dir, d.name)) : /\.(ts|svelte)$/.test(d.name) ? [posix.join(dir, d.name)] : [],
  );

const FAILED = "The users couldn't be read.";

test('a failure says the words written for the user, else what failed: never a bare status or a script error', async () => {
  assert.ok(rule, 'lib/said.ts: one rule for what a failure says');
  const { Said, errorWords } = rule!;
  // The guest page's own (its fields given in its constructor: loaded once the rule is there).
  const { GuestError } = await import('../../src/guest/api.ts');
  const cases: [unknown, string][] = [
    [new ApiError('That name is taken.', false, 409), 'That name is taken.'],
    [new ApiError(UNREACHED), UNREACHED],
    [new ServerError('The server no longer takes this sign-in', true), 'The server no longer takes this sign-in'],
    [new ScrobbleError('ListenBrainz does not know this token', true), 'ListenBrainz does not know this token'],
    [new GuestError('Not so fast: try again in a moment.', 429), 'Not so fast: try again in a moment.'],
    [new Said('That album has no tracks.'), 'That album has no tracks.'],
    [new ApiError('Server returned 500', true, 500), FAILED],
    [new ApiError('Asked too often', true), FAILED],
    [new TypeError('Failed to fetch'), FAILED],
    [new Error('Cannot read properties of null'), FAILED],
    ['a string thrown', FAILED],
    [null, FAILED],
  ];
  for (const [e, words] of cases) assert.equal(errorWords(e, FAILED), words, `${e instanceof Error ? e.constructor.name : typeof e}: ${String(e)}`);
});

test("a toast says the same: the page's own words too, a script error never", () => {
  assert.ok(rule, 'lib/said.ts: one rule for what a failure says');
  toast.fail(new rule!.Said('Those albums have no tracks.'), 'Could not start playing');
  assert.equal(toast.current?.text, 'Those albums have no tracks.');
  toast.fail(new TypeError('Failed to fetch'), 'Could not start playing');
  assert.equal(toast.current?.text, 'Could not start playing');
  toast.dismiss();
});

test("no place shows an error's own message as it came", () => {
  // `x instanceof …Error ? x.message : …` (and `… && x.message ? x.message`): every message as it came, a bare status and a
  // script's error too. The words on screen go through `errorWords`; a log line keeps all of it (`errorDetail`).
  const RAW = /instanceof\s+\w*Error\s*(?:&&\s*[\w.?!]+\.message\s*)?\?\s*[\w.?!]+\.message\b/;
  const raw = sources('.')
    .filter((f) => f !== 'lib/said.ts')
    .flatMap((f) =>
      readFileSync(join(SRC, f), 'utf8')
        .split(/\r?\n/)
        .flatMap((line, i) => (RAW.test(line) ? [`${f}:${i + 1}`] : [])),
    );
  assert.deepEqual(raw, [], "an error's own message on screen");
});
