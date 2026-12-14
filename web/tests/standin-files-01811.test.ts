// 0.18.11's gate: crates.e2e.mjs is a real server's (it saves, reads words through search, edits with the crate's rev), and the
// stand-in has no crates. The stand-in runner leaves out every file whose first line names the real server (`// e2e: real server`);
// scripts/browser-e2e.sh runs them all.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const { standinFiles, REAL_SERVER } = await import('../e2e/standinFiles.mjs');
const WEB = fileURLToPath(new URL('..', import.meta.url));
const first = (file: string) => readFileSync(join(WEB, file), 'utf8').split('\n')[0];

test("the stand-in runs no real server's file", () => {
  const files: string[] = standinFiles();
  assert.ok(!files.includes('e2e/crates.e2e.mjs'), "crates.e2e.mjs is the real server's");
  assert.ok(files.includes('e2e/sessions.e2e.mjs'), 'the others run');
  assert.ok(files.every((f) => !first(f).startsWith(REAL_SERVER)), 'none of them names the real server');
});

test("crates.e2e.mjs names the real server on its first line", () => {
  assert.equal(typeof REAL_SERVER, 'string');
  assert.ok(first('e2e/crates.e2e.mjs').startsWith(REAL_SERVER), first('e2e/crates.e2e.mjs'));
});
