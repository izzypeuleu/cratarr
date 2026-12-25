// Which of the pure core's test failures are already known, and which are new.
//
// The page step stopped trusting an exit status for the same reason this exists: a suite that is red no matter what the
// change is says nothing about the change. A failure is listed here only when it predates every change we can make --
// upstream's, or otherwise outside our reach. The first entry this file ever held failed that test: it was recorded as
// the maintainer's unfinished migration, and `git blame` showed it was our own PR #7. It was fixed instead.
//
// Same rules as the page's list: a failure that is not listed fails the gate; a listed failure that starts passing fails
// it too, so the list only shrinks. It is read from nextest's JUnit report, not from an exit code.
//
//   node scripts/gate/no-new-rust-failures.mjs <report folder> [list]
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const [reports, listPath = 'server/tests/known-failures.txt'] = process.argv.slice(2);
if (!reports) {
	console.error('usage: no-new-rust-failures.mjs <report folder> [list]');
	process.exit(2);
}

if (!existsSync(reports)) {
	console.error(`no-new-rust-failures: ${reports} does not exist -- the tests produced no report, so there is nothing to judge`);
	process.exit(1);
}

const files = readdirSync(reports).filter((name) => name.startsWith('junit-') && name.endsWith('.xml'));
if (files.length === 0) {
	console.error(`no-new-rust-failures: no JUnit report in ${reports} -- a run that reported nothing is not a pass`);
	process.exit(1);
}

/** classname::name -> failed, over every step's report. */
const results = new Map();
for (const file of files) {
	const xml = readFileSync(join(reports, file), 'utf8');
	for (const chunk of xml.split('<testcase ').slice(1)) {
		const head = chunk.slice(0, chunk.indexOf('>'));
		// Anchored to a space: `name="..."` also matches inside `classname="..."`, which silently files every failure
		// under its class instead of its test.
		const attribute = (name) => new RegExp(`(?:^|\\s)${name}="([^"]*)"`).exec(head)?.[1] ?? '';
		const key = `${attribute('classname')}::${attribute('name')}`;
		// A self-closing <testcase/> has no children, so it passed; a failure or error child is what we are counting.
		// `flakyFailure` counts too: server/.config/nextest.toml sets retries = 2 with flaky-result = "fail", so a test
		// that fails once and passes on a retry is recorded as flaky -- and a flake that passes silently here would be
		// the same fail-open hole this whole file exists to close.
		const body = chunk.slice(0, Math.max(chunk.indexOf('</testcase>'), 0) || chunk.indexOf('/>') + 2);
		const failed = /<(failure|error|flakyFailure|flakyError)[\s>]/.test(body);
		results.set(key, (results.get(key) ?? false) || failed);
	}
}

if (results.size === 0) {
	console.error('no-new-rust-failures: the report names no tests at all -- nothing ran, which is not a pass');
	process.exit(1);
}

const known = existsSync(listPath)
	? readFileSync(listPath, 'utf8')
			.split('\n')
			.map((line) => line.trim())
			.filter((line) => line && !line.startsWith('#'))
	: [];

const failed = [...results].filter(([, didFail]) => didFail).map(([key]) => key);
const bare = (key) => key.split('::').at(-1);

const knownSet = new Set(known);
const failedBare = new Set(failed.flatMap((key) => [key, bare(key)]));
const isKnown = (key) => knownSet.has(key) || knownSet.has(bare(key));

const newFailures = failed.filter((key) => !isKnown(key));
const fixedFailures = known.filter((entry) => !failedBare.has(entry));
const total = results.size;

if (newFailures.length === 0 && fixedFailures.length === 0) {
	const listed = known.length ? `, ${known.length} known` : '';
	console.log(`no-new-rust-failures: ${total} test(s), ${failed.length} failure(s)${listed} -- all of them expected`);
	process.exit(0);
}

if (newFailures.length) {
	console.error(`no-new-rust-failures: ${newFailures.length} failure(s) not on ${listPath}:`);
	for (const key of newFailures) console.error(`  ${key}`);
}
if (fixedFailures.length) {
	console.error(`no-new-rust-failures: ${fixedFailures.length} listed failure(s) did not fail this time, so the list is stale:`);
	for (const key of fixedFailures) console.error(`  ${key}`);
	console.error(`  Remove them from ${listPath}: the list may only shrink, or "known" becomes "everything".`);
}
process.exit(1);
