// Tests for the judge that decides whether a page-suite failure is new.
//
// The reviewer's point on the first round was fair: the parser's edge cases were found by hand, in a scratch directory,
// against a real suite, and then thrown away. A check that decides whether the gate is green has to carry its own
// proof, or the next edit to it is trusted on faith.
//
// Run: node --test scripts/gate/no-new-failures.test.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';

const judge = fileURLToPath(new URL('./no-new-failures.mjs', import.meta.url));

/** Run the judge over a log and a list; return its status and streams. */
function judgeLog(log, known = '', suites) {
	const dir = mkdtempSync(join(tmpdir(), 'no-new-failures-'));
	const logPath = join(dir, 'suite.tap');
	const listPath = join(dir, 'known.txt');
	writeFileSync(logPath, log);
	writeFileSync(listPath, known);
	const args = [judge, logPath, listPath, ...(suites ? [String(suites)] : [])];
	try {
		const out = execFileSync(process.execPath, args, { encoding: 'utf8', stdio: 'pipe' });
		return { status: 0, out, err: '' };
	} catch (error) {
		return { status: error.status, out: error.stdout ?? '', err: error.stderr ?? '' };
	} finally {
		// The fixtures are disposable, so they are removed rather than left for the next run to trip over.
		rmSync(dir, { recursive: true, force: true });
	}
}

const failing = (name, file) => `# Subtest: ${file}
    # Subtest: ${name}
    not ok 1 - ${name}
      ---
      location: '/repo/web/${file}:10:3'
      ...
not ok 1 - ${file}
`;

const known = 'tests/x.test.ts :: a test that fails\n';

test('a listed failure, and nothing else, passes', () => {
	const { status, out } = judgeLog(`TAP version 13\n${failing('a test that fails', 'tests/x.test.ts')}`, known);
	assert.equal(status, 0);
	assert.match(out, /1 failure\(s\), 1 known/);
});

test('an unlisted failure fails and is named', () => {
	const { status, err } = judgeLog(`TAP version 13\n${failing('a new break', 'tests/x.test.ts')}`, known);
	assert.equal(status, 1);
	assert.match(err, /a new break/);
	assert.match(err, /not on the list/);
});

test('a listed failure that now passes fails, so the list can only shrink', () => {
	const { status, err } = judgeLog('TAP version 13\nok 1 - tests/x.test.ts\n', known);
	assert.equal(status, 1);
	assert.match(err, /did not fail this time/);
});

test('a log with no TAP header is a suite that never ran, and never a pass', () => {
	const { status, err } = judgeLog('ELIFECYCLE  Test failed. See above.\n', known);
	assert.equal(status, 1);
	assert.match(err, /no TAP header/);
});

test('a file that fails to load counts, even though it has no child failures', () => {
	const log = `TAP version 13
not ok 1 - tests/broken.test.ts
  ---
  error: 'SyntaxError: Unexpected token'
  ...
`;
	const { status, err } = judgeLog(log, '');
	assert.equal(status, 1);
	assert.match(err, /tests\/broken\.test\.ts :: the file did not load/);
});

test("a file's own line is not counted twice beside its children", () => {
	const { status, out } = judgeLog(`TAP version 13\n${failing('a test that fails', 'tests/x.test.ts')}`, known);
	assert.equal(status, 0);
	assert.match(out, /1 failure\(s\)/, 'the rollup line must not add a second failure');
});

test('a baseline entry for one file does not silence the same test name in another', () => {
	const log = `TAP version 13\n${failing('shares a name', 'tests/other.test.ts')}\n`;
	const listedElsewhere = 'tests/x.test.ts :: shares a name\n';
	const { status, err } = judgeLog(log, listedElsewhere);
	assert.equal(status, 1, 'the file is part of the identity when both sides name one');
	assert.match(err, /tests\/other\.test\.ts :: shares a name/);
});

test('a baseline entry with no file still matches that name in any file', () => {
	const log = `TAP version 13\n${failing('shares a name', 'tests/other.test.ts')}\n`;
	const { status } = judgeLog(log, 'shares a name\n');
	assert.equal(status, 0, 'an entry that names no file is the only one allowed to match across files');
});

test('entries are per platform, so an entry from another one neither passes nor fails here', () => {
	const log = `TAP version 13\n${failing('a test that fails', 'tests/x.test.ts')}\n`;
	// The opposite of whatever this machine is: a literal 'linux' would make this test assert nothing where CI runs.
	const other = process.platform === 'darwin' ? 'linux' : 'darwin';
	const { status, err } = judgeLog(log, `[${other}] tests/x.test.ts :: a test that fails\n`);
	assert.equal(status, 1, 'an entry tagged for another platform must not suppress this failure');
	assert.match(err, /not on the list/);
});

test('a suite that starts and never reports a summary is not a pass', () => {
	// Two headers -- so the suit-count check is satisfied -- but only one summary: the second suite began and died.
	// Nothing below may read that as "clean".
	const log = `TAP version 13\n# tests 5\n# pass 5\n# fail 0\nTAP version 13\nok 1 - tests/y.test.ts\n`;
	const { status, err } = judgeLog(log, '', 2);
	assert.equal(status, 1);
	assert.match(err, /reported a summary/);
});

test('a suite that reports zero tests is not a pass', () => {
	const log = `TAP version 13\n# tests 0\n# pass 0\n# fail 0\n`;
	const { status, err } = judgeLog(log, '', 1);
	assert.equal(status, 1);
	assert.match(err, /zero tests/);
});

test('a summary that admits fewer failures than the log contains is refused', () => {
	const log = `TAP version 13\n${failing('a test that fails', 'tests/x.test.ts')}# tests 1\n# pass 1\n# fail 0\n`;
	const { status, err } = judgeLog(log, '', 1);
	assert.equal(status, 1);
	assert.match(err, /disagreeing counts/);
});

test('a summary that admits MORE failures than the parser read is refused, because that is the fail-open case', () => {
	// The summary says two tests failed; the parser recognised one. Whatever the second looks like, a verdict that
	// ignores it is wrong -- and this is the direction that would let a real failure through unseen.
	const log = `TAP version 13\n${failing('a test that fails', 'tests/x.test.ts')}# tests 2\n# pass 0\n# fail 2\n`;
	const { status, err } = judgeLog(log, 'tests/x.test.ts :: a test that fails\n', 1);
	assert.equal(status, 1, 'a known failure plus an unread one must not pass on the strength of the known one');
	assert.match(err, /the summary reports 2 failure\(s\), the log was read as 1/);
});
