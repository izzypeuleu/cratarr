// 0.18.11's real-server browser run: four files drive the stand-in through its own address (`/api/standin/…`, e2e/standin.mjs),
// and cut.e2e.mjs reads its own data (its tracks' ids), which a real Cratarr has not, so on one they can only fail.
// scripts/browser-e2e.sh runs the real server's list: every file but those whose first line names the stand-in (`STANDIN`), and
// a file that calls the stand-in's address carries that mark.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const mod = await import('../e2e/standinFiles.mjs');
const WEB = fileURLToPath(new URL('..', import.meta.url));
const read = (file: string) => readFileSync(join(WEB, file), 'utf8');

test("the real server runs no file that drives the stand-in", () => {
  assert.equal(typeof mod.realServerFiles, 'function', 'realServerFiles');
  const files: string[] = mod.realServerFiles();
  for (const f of ['e2e/cut.e2e.mjs', 'e2e/index.e2e.mjs', 'e2e/kept.e2e.mjs', 'e2e/offline.e2e.mjs', 'e2e/queue.e2e.mjs'])
    assert.ok(!files.includes(f), `${f} is the stand-in's`);
  assert.ok(files.includes('e2e/crates.e2e.mjs') && files.includes('e2e/sessions.e2e.mjs'), 'the real server runs the rest');
  assert.ok(files.every((f) => !read(f).includes(mod.STANDIN_ADDRESS)), "none of them calls the stand-in's address");
});

// A file drives the stand-in by its address or through views.mjs's `standin(page, …)` (2026-12-08: five of 0.19's files called
// the helper, carried no mark, and failed on the real server's first run).
const drives = (text: string) => text.includes(mod.STANDIN_ADDRESS) || /\bstandin\(/.test(text);

test("a file that drives the stand-in, by its address or its helper, names the stand-in on its first line", () => {
  assert.equal(typeof mod.STANDIN, 'string', 'STANDIN');
  const unmarked = mod.standinFiles().filter((f: string) => drives(read(f)) && !read(f).split('\n')[0].startsWith(mod.STANDIN));
  assert.deepEqual(unmarked, [], 'files that drive the stand-in with no mark');
});

test("scripts/browser-e2e.sh runs the real server's list, not every file", () => {
  const script = read('../scripts/browser-e2e.sh');
  assert.ok(!/e2e\/\*\.e2e\.mjs/.test(script), 'no glob of every file');
  assert.match(script, /realServerFiles/, "the real server's list");
});
