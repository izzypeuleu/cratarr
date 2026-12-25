#!/usr/bin/env node
// Fails only on failures that are new.
//
// main's suite has three failures that predate any of our work (tests/isolated/golden-frames.test.ts: standard,
// standard-metered, example:fire -- a ~1% float drift in the flame's position). While they sit there, "the gate is
// red" says nothing about the change being tested: every lane has to know, from memory, which red is the baseline.
// That is exactly the reliance on memory this file removes.
//
// The rule is Chromium's TestExpectations and ArchUnit's FreezingArchRule in miniature: a known failure is listed,
// anything not listed fails the build, and a listed failure that has started passing is also an error -- the list may
// only shrink once main is green, so nobody can quietly keep a stale entry and widen what "red" is allowed to mean.
//
// Usage: node scripts/gate/no-new-failures.mjs <tap-log> [known-failures-file]
//   The log is `node --test --test-reporter=tap ...` output. Default list: web/tests/known-failures.txt.
import { readFileSync } from 'node:fs';

const [logPath, listPath = 'web/tests/known-failures.txt', expectedSuites] = process.argv.slice(2);

if (!logPath) {
	console.error('no-new-failures: give the TAP log as the first argument');
	process.exit(2);
}

let log;
try {
	log = readFileSync(logPath, 'utf8');
} catch (error) {
	console.error(`no-new-failures: cannot read ${logPath}: ${error.message}`);
	process.exit(2);
}

let known = new Set();
try {
	known = new Set(
		readFileSync(listPath, 'utf8')
			.split('\n')
			.map((line) => line.replace(/#.*$/, '').trim())
			.filter(Boolean),
	);
} catch {
	console.error(`no-new-failures: ${listPath} is missing; an empty list means no failure is known, which is the default`);
}

// A log with no TAP in it means the suite did not run: a crashed process, a missing dependency, a typo in the script.
// Judging that as "no failures" turned a broken run into a green gate -- the one lie this check must never tell.
if (!/^TAP version \d+/m.test(log)) {
	console.error('no-new-failures: the log carries no TAP header -- the suite did not run, so there are no results to judge');
	process.exit(1);
}

// The page step runs two suites. A run that dies between them leaves a log that looks like a clean pass to everything
// below, so the expected count is stated rather than assumed: half a suite is not a green gate.
const suites = (log.match(/^TAP version \d+/gm) ?? []).length;
if (expectedSuites && suites < Number(expectedSuites)) {
	console.error(
		`no-new-failures: only ${suites} of ${expectedSuites} suites produced results -- the run did not finish, so its silence means nothing`,
	);
	process.exit(1);
}

// A TAP header proves a suite STARTED, not that it finished. Only the summary proves the second thing, so the summary
// is what the gate asks for: a suite that prints a header and dies has no `# tests` line at all, and would otherwise be
// indistinguishable from a suite with nothing to report.
const summaries = [...log.matchAll(/^# tests (\d+)/gm)].map((match) => Number(match[1]));
if (expectedSuites && summaries.length < Number(expectedSuites)) {
	console.error(
		`no-new-failures: only ${summaries.length} of ${expectedSuites} suites reported a summary -- a suite that starts and never finishes is not a pass`,
	);
	process.exit(1);
}
if (summaries.some((count) => count === 0)) {
	console.error('no-new-failures: a suite reported zero tests -- it ran nothing, and running nothing is not a pass');
	process.exit(1);
}

/** key -> how many times it failed, so a flaky repeat is visible rather than merged away. */
const failures = new Map();
/** Files that reported a failure at file level: a load or syntax error, which has no children of its own. */
const fileLevel = new Set();
/** Files that did report child failures, so their file-level rollup is not counted a second time. */
const withChildren = new Set();
let seen = 0;

const lines = log.split('\n');
for (let i = 0; i < lines.length; i += 1) {
	const failure = /^\s*not ok\s+\d+\s+-\s+(.+)$/.exec(lines[i].trimEnd());
	if (!failure) continue;

	const name = failure[1].trim();
	// A file's own line is either the rollup of failures counted below, or -- when it has no children at all -- the
	// only evidence that the file never loaded. Skipping it made a broken import invisible: the suite looked clean.
	if (/\.test\.ts$/.test(name)) {
		fileLevel.add(name);
		continue;
	}

	// The file is named only in the diagnostic block that follows the failure, as
	// `location: '/abs/path/web/tests/isolated/x.test.ts:28:3'`. It has to be read from there because
	// `--experimental-test-isolation=none` runs every file in one process, so node emits no enclosing subtest to
	// attribute it to. The first version of this parser assumed such a subtest and reported every failure bare, which
	// silently matched nothing on the list -- caught only by running it on the real suite.
	let file = '';
	for (let j = i + 1; j < Math.min(i + 40, lines.length); j += 1) {
		const trimmed = lines[j].trim();
		// Stop at the block's end or at the next record. Without this a failure that has no location of its own
		// borrows the next test's, and is filed against the wrong file.
		if (trimmed === '...' || /^(ok|not ok) \d+/.test(trimmed)) break;
		const location = /location:\s*'(.+?)'/.exec(lines[j]);
		if (!location) continue;
		const inside = /\/web\/(tests\/[^:]+\.test\.ts)/.exec(location[1].replace(/\\/g, '/'));
		if (inside) file = inside[1];
		break;
	}

	const key = file ? `${file} :: ${name}` : name;
	failures.set(key, (failures.get(key) ?? 0) + 1);
	if (file) withChildren.add(file);
	seen += 1;
}

// A file that failed to load reports only its own line, without children. Those are failures and they count; a file
// whose line merely rolls up failures already counted does not, or every failing file would count twice.
for (const file of fileLevel) {
	if (withChildren.has(file)) continue;
	failures.set(`${file} :: the file did not load`, 1);
	seen += 1;
}

// Compare by the test's own name ONLY when one side has nothing better. Where both sides name a file, the file is part
// of the identity: two files may hold a test of the same name, and matching on the name alone lets a failure in one be
// silenced by a baseline entry for the other. The reviewer raised this twice; the first fix ignored it.
//
// An entry may also carry the platform it was seen on -- `[darwin] tests/... :: name` -- and is ignored anywhere else.
// That is not a convenience: the three golden-frame failures reproduce on macOS arm64 and pass on Linux amd64 (the
// page step is green in CI while the same suite is red here), so an untagged list would make CI fail for the opposite
// reason it fails here. Naming the platform keeps both honest, and records where the drift actually lives.
const bare = (value) => value.split(' :: ').at(-1).trim();
const platform = process.platform;
const everyEntry = [...known];
const elsewhere = everyEntry.filter((entry) => {
	const tag = /^\[(\w+)\]/.exec(entry);
	return tag && tag[1] !== platform;
});
const here = everyEntry.filter((entry) => !elsewhere.includes(entry)).map((entry) => entry.replace(/^\[\w+\]\s*/, ''));

/** Entries that name a file, keyed by the whole entry: these match only that file's test. */
const knownExact = new Map(here.filter((entry) => entry.includes(' :: ')).map((entry) => [entry, entry]));
/** Entries that name no file, keyed by the test's name alone: these are the only ones allowed to match any file. */
const knownBare = new Map(here.filter((entry) => !entry.includes(' :: ')).map((entry) => [bare(entry), entry]));

const failedKeys = [...failures.keys()];
const matches = (key) => knownExact.has(key) || knownBare.has(bare(key));

const newFailures = failedKeys
	.filter((key) => !matches(key))
	.map((key) => ({ key, count: failures.get(key) }));
/** A listed entry is fixed when no failure matched it, under the same rule that decided whether a failure matched. */
const fixedFailures = [
	...knownExact.keys().filter((entry) => !failedKeys.includes(entry)),
	...knownBare.keys().filter((name) => !failedKeys.some((key) => bare(key) === name)),
];

// The summary's own count is the outside check on this parser, and it has to hold in BOTH directions. Guarding only
// `reported < seen` catches a parser that invents failures -- harmless, it fails loudly. The dangerous direction is
// `reported > seen`: the summary admits to failures the parser never read (a form it does not recognise, a truncated
// block), and every one of them would be missing from the verdict. That is the fail-open case, so the counts must be
// equal, not merely ordered.
const reportedFails = [...log.matchAll(/^# fail (\d+)/gm)].reduce((sum, match) => sum + Number(match[1]), 0);
if (expectedSuites && reportedFails !== seen) {
	console.error(
		`no-new-failures: the summary reports ${reportedFails} failure(s), the log was read as ${seen} -- disagreeing counts mean the verdict is missing something, so it is not given`,
	);
	process.exit(1);
}

if (newFailures.length === 0 && fixedFailures.length === 0) {
	const listed = here.length ? `, ${here.length} known` : '';
	console.log(`no-new-failures: ${seen} failure(s)${listed} -- all of them expected`);
	process.exit(0);
}

if (newFailures.length > 0) {
	console.error(`\nno-new-failures: ${newFailures.length} failure(s) that are not on the list:`);
	for (const { key, count } of newFailures) {
		console.error(`  ${key}${count > 1 ? `  (${count}x)` : ''}`);
	}
	console.error('\n  This is the change being tested. Fix it, or -- if it predates the change and you have proved that --');
	console.error(`  add it to ${listPath} with the reason, in the same commit.`);
}

if (fixedFailures.length > 0) {
	console.error(`\nno-new-failures: ${fixedFailures.length} listed failure(s) did not fail this time:`);
	for (const entry of fixedFailures) console.error(`  ${entry}`);
	console.error('\n  A listed failure that now passes must leave the list, in this commit. The list only shrinks --');
	console.error('  otherwise "known" slowly becomes "everything", which is the same as having no gate.');
}

process.exit(1);
