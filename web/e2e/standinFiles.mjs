// The browser test files the stand-in runs (e2e/standin-run.mjs, with no files named): every e2e/*.e2e.mjs but those whose first
// line names the real server (`REAL_SERVER`: they need what the stand-in does not stand in for, crates, search, a crate's rev),
// as `e2e/<name>` from web/. scripts/browser-e2e.sh, the real server, runs `realServerFiles`: every file but those whose first
// line names the stand-in (`STANDIN`: they drive it through its own address, or read its own data; a real Cratarr has neither).
import { readdirSync, readFileSync } from 'node:fs';

const DIR = new URL('./', import.meta.url);

/** A file's first line beginning so: the real server's alone. */
export const REAL_SERVER = '// e2e: real server';
/** A file's first line beginning so: the stand-in's alone (it drives the stand-in, or reads its own data). */
export const STANDIN = '// e2e: stand-in';

/** The stand-in's own address (e2e/standin.mjs): a file that calls it drives the stand-in, and is the stand-in's alone. */
export const STANDIN_ADDRESS = '/api/standin/';

const files = () => readdirSync(DIR).filter((f) => f.endsWith('.e2e.mjs')).sort();
const text = (f) => readFileSync(new URL(f, DIR), 'utf8');

/** The browser test files a real server runs: every one but the stand-in's (`STANDIN` on its first line; a file that calls its
 *  address carries it, tests/realserver-files-01811). */
export function realServerFiles() {
  return files()
    .filter((f) => !text(f).split('\n')[0].startsWith(STANDIN))
    .map((f) => `e2e/${f}`);
}

export function standinFiles() {
  return readdirSync(DIR)
    .filter((f) => f.endsWith('.e2e.mjs'))
    .filter((f) => !readFileSync(new URL(f, DIR), 'utf8').split('\n')[0].startsWith(REAL_SERVER))
    .sort()
    .map((f) => `e2e/${f}`);
}
