// A run whose bodies skipped is not a green run, and `ios/check.sh` used to say it was.
//
// Measured 2026-12-27 in the simulator, with a probe body that throws `XCTSkip` beside a body that passes:
//
//   every body skipped       -> `{"result":"Skipped",  "passedTests":0, "failedTests":0, "skippedTests":1}`
//   one passes, one skips    -> `{"result":"Passed",   "passedTests":1, "failedTests":0, "skippedTests":1}`
//
// and `xcodebuild` exits **0** for both, printing `** TEST EXECUTE SUCCEEDED **`. `check.sh` read that exit
// status as the verdict and only *grepped* the counts, so it printed `check: every suite green` over a run in
// which a body had proved nothing — exactly the state `SPEC.md` calls "a skip is no proof, never a pass", and
// the state the sign-in skip puts the whole UI suite in when the simulator's session is gone.
//
// `check.sh verdict <summary.json>` is the answer that was missing. This file holds it to every shape a run
// can produce: a clean one, one skipped body, every body skipped, a failed body, no counts, no bodies, a count
// that is not a whole number — and the shapes it cannot read, because a check that cannot read its own input
// must not answer green.
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const dir = mkdtempSync(join(tmpdir(), 'cratarr-verdict-'));
after(() => rmSync(dir, { recursive: true, force: true }));

/** Write one summary and ask `check.sh` for its verdict. */
function verdict(name: string, body: string) {
	const path = join(dir, `${name}.json`);
	writeFileSync(path, body);
	try {
		const out = execFileSync('sh', ['ios/check.sh', 'verdict', path], {
			cwd: repo,
			encoding: 'utf8',
			stdio: ['ignore', 'pipe', 'pipe'],
		});
		return { status: 0, said: out };
	} catch (e) {
		const err = e as { status?: number; stdout?: string; stderr?: string };
		return { status: err.status ?? -1, said: `${err.stdout ?? ''}${err.stderr ?? ''}` };
	}
}

test('a run where every body passed is green', () => {
	const got = verdict('green', '{"result":"Passed","passedTests":21,"failedTests":0,"skippedTests":0}');
	assert.equal(got.status, 0, `a clean summary was refused: ${got.said}`);
	assert.match(got.said, /green/, `the verdict did not say it was green: ${got.said}`);
});

test('a run with one body skipped is not green, even though the result says Passed', () => {
	// The measured shape: `xcodebuild` exits 0 and the summary says `Passed`. Only the skip count tells.
	const got = verdict('one-skipped', '{"result":"Passed","passedTests":1,"failedTests":0,"skippedTests":1}');
	assert.equal(got.status, 1, `a skipped body read as green (exit ${got.status}): ${got.said}`);
	assert.match(got.said, /skipped/i, `the verdict did not name the skip: ${got.said}`);
});

test('a run in which every body skipped is not green', () => {
	const got = verdict('all-skipped', '{"result":"Skipped","passedTests":0,"failedTests":0,"skippedTests":1}');
	assert.equal(got.status, 1, `an all-skipped run read as green (exit ${got.status}): ${got.said}`);
});

test('a run with a failed body is not green', () => {
	const got = verdict('failed', '{"result":"Failed","passedTests":20,"failedTests":1,"skippedTests":0}');
	assert.equal(got.status, 1, `a failed body read as green (exit ${got.status}): ${got.said}`);
	assert.match(got.said, /failed/i, `the verdict did not name the failure: ${got.said}`);
});

test('a summary the check cannot read is not green', () => {
	// `xcresulttool` writes nothing when a bundle is missing or half-written. Silence is not a pass.
	const got = verdict('unreadable', 'not json at all');
	assert.equal(got.status, 1, `an unreadable summary read as green (exit ${got.status}): ${got.said}`);
});

test('a summary with no counts at all is not green', () => {
	// Measured on 45403e59: `{"result":"Passed"}` answered `verdict: green — 0 passed, 0 failed, 0 skipped`
	// and exited 0 — a summary of nothing counted as a pass, because a missing count became 0 silently.
	const got = verdict('countless', '{"result":"Passed"}');
	assert.equal(got.status, 1, `a run with no counts read as green (exit ${got.status}): ${got.said}`);
});

test('an empty run is not green', () => {
	// A suite that executed nothing proves nothing, whatever it calls itself.
	const got = verdict('empty', '{"result":"Passed","passedTests":0,"failedTests":0,"skippedTests":0}');
	assert.equal(got.status, 1, `an empty run read as green (exit ${got.status}): ${got.said}`);
});

test('a summary that is not an object answers with a verdict, not a traceback', () => {
	// Fail-closed by accident is not fail-closed: a list raised `AttributeError` and Python's exit 1 made the
	// run red for the wrong reason, with no line a person can read.
	const got = verdict('not-an-object', '["Passed"]');
	assert.equal(got.status, 1, `a non-object summary read as green (exit ${got.status}): ${got.said}`);
	assert.match(got.said, /^verdict: not green/m, `the answer was not a verdict: ${got.said}`);
	assert.doesNotMatch(got.said, /Traceback/, `the answer was a traceback: ${got.said}`);
});

test('a count that is a boolean is not a count', () => {
	// `bool` is a subclass of `int` in Python, so `isinstance(value, int)` let this through and answered
	// `green — True passed` with exit 0.
	const got = verdict(
		'boolean-count',
		'{"result":"Passed","passedTests":true,"failedTests":false,"skippedTests":false}',
	);
	assert.equal(got.status, 1, `a boolean count read as green (exit ${got.status}): ${got.said}`);
	assert.doesNotMatch(got.said, /True passed/, `the verdict printed a boolean as a count: ${got.said}`);
});

test('a negative count is not a count', () => {
	// `-1` is truthy, so it passed the "did any body run" check and answered `green — -1 passed`.
	const got = verdict('negative-count', '{"result":"Passed","passedTests":-1,"failedTests":0,"skippedTests":0}');
	assert.equal(got.status, 1, `a negative count read as green (exit ${got.status}): ${got.said}`);
	assert.doesNotMatch(got.said, /-1 passed/, `the verdict printed a negative as a count: ${got.said}`);
});

test('the suites are held to that verdict, not to a grep of their counts', () => {
	// The counts above are only worth anything if `run_suite` asks for the verdict: the script used to print
	// them and decide nothing. This is a wiring assertion, not a behavioural one — the bodies above are
	// the behaviour.
	const script = readFileSync(join(repo, 'ios/check.sh'), 'utf8');
	assert.match(script, /verdict "\$summary"/, 'run_suite does not hand its summary to the verdict');
	assert.doesNotMatch(
		script,
		/wait "\$pid" \|\| fail=1\n\s+xcrun xcresulttool get test-results summary[^\n]*\n\s+\| grep/,
		'run_suite still greps its summary instead of deciding on it',
	);
});

/** Write one node test log and ask `check.sh` for its counts. */
function counts(name: string, body: string) {
	const path = join(dir, `${name}.log`);
	writeFileSync(path, body);
	try {
		const out = execFileSync('sh', ['ios/check.sh', 'counts', path], {
			cwd: repo,
			encoding: 'utf8',
			stdio: ['ignore', 'pipe', 'pipe'],
		});
		return { status: 0, said: out };
	} catch (e) {
		const err = e as { status?: number; stdout?: string; stderr?: string };
		return { status: err.status ?? -1, said: `${err.stdout ?? ''}${err.stderr ?? ''}` };
	}
}

// Node 24's default reporter writes `ℹ`; the TAP reporter writes `#`. `check.sh` read only the `#` shape, so the
// contract guard's counts were invisible while the guard was green (measured 2026-12-28: 0 matching lines).
test('the counts are read from node default reporter output', () => {
	const run = counts('spec-reporter', 'ℹ tests 60\nℹ suites 0\nℹ pass 60\nℹ fail 0\nℹ cancelled 0\nℹ skipped 0\n');
	assert.equal(run.status, 0, `counts refused a clean node log: ${run.said}`);
	assert.match(run.said, /counts: 60 tests, 60 pass, 0 fail, 0 skipped/, `the counts line does not read the numbers: ${run.said}`);
});

test('the counts are read from TAP reporter output', () => {
	const run = counts('tap-reporter', '# tests 60\n# suites 0\n# pass 60\n# fail 0\n');
	assert.equal(run.status, 0, `counts refused a clean TAP log: ${run.said}`);
	assert.match(run.said, /counts: 60 tests, 60 pass, 0 fail/, `the counts line does not read the numbers: ${run.said}`);
});

test('a log with a failing body is not counted as green', () => {
	const run = counts('failing', 'ℹ tests 60\nℹ pass 58\nℹ fail 2\nℹ skipped 0\n');
	assert.equal(run.status, 1, `counts called a failing log green: ${run.said}`);
	assert.match(run.said, /58 pass, 2 fail/, `the counts line hides the failures: ${run.said}`);
});

test('a log with no counts cannot read as green', () => {
	const run = counts('no-counts', 'something ran here\nnothing was counted\n');
	assert.equal(run.status, 1, `counts called an uncountable log green: ${run.said}`);
	assert.match(run.said, /no-counts\.log/, `the refusal does not name the log it could not count: ${run.said}`);
});

// An empty run has a summary block but no bodies: `tests 0` answered green before this, so a guard
// that never ran read as proof.
test('a run that executed no body is not counted as green', () => {
	const run = counts('no-bodies', 'ℹ tests 0\nℹ pass 0\nℹ fail 0\nℹ cancelled 0\nℹ skipped 0\n');
	assert.equal(run.status, 1, `counts called an empty run green: ${run.said}`);
});

// `cancelled` was parsed and dropped: a run interrupted mid-body still printed green.
test('a cancelled body is not counted as green', () => {
	const run = counts('cancelled', 'ℹ tests 4\nℹ pass 3\nℹ fail 0\nℹ cancelled 1\nℹ skipped 0\n');
	assert.equal(run.status, 1, `counts called a run with a cancelled body green: ${run.said}`);
	assert.match(run.said, /1 cancelled/, `the counts line hides the cancelled body: ${run.said}`);
});

// The sibling `verdict()` treats a skip as no proof (`a skip is no proof`); `counts` read it and ignored it.
test('a skipped body is not counted as green', () => {
	const run = counts('skipped', 'ℹ tests 4\nℹ pass 4\nℹ fail 0\nℹ cancelled 0\nℹ skipped 1\n');
	assert.equal(run.status, 1, `counts called a run with a skipped body green: ${run.said}`);
	assert.match(run.said, /1 skipped/, `the counts line hides the skipped body: ${run.said}`);
});

// Node writes its summary at the END of the log, and a test's own output can quote a count line.
// First match won, so the decoy overrode the real summary; the last block is the reporter's.
test('the last summary in the log wins, not an earlier line that looks like one', () => {
	const run = counts('decoy', 'ℹ tests 1\nℹ pass 1\nℹ fail 0\n… the real summary follows …\nℹ tests 60\nℹ pass 60\nℹ fail 0\nℹ cancelled 0\nℹ skipped 0\n');
	assert.equal(run.status, 0, `counts refused a clean log that quotes a count line earlier: ${run.said}`);
	assert.match(run.said, /counts: 60 tests, 60 pass, 0 fail/, `counts read the decoy line instead of the summary: ${run.said}`);
});

// Pin the `all` section to the parser: a regression to the `#`-only grep would re-create the
// invisible-counts bug under the default reporter.
test("the all section reads the contract guard's counts, not a grep of its log", () => {
	const script = readFileSync(join(repo, 'ios', 'check.sh'), 'utf8');
	assert.match(script, /counts \.\.\/ios\/build\/check-guard\.log/, 'ios/check.sh no longer calls counts for the contract guard log');
	assert.doesNotMatch(script, /grep -E '\^# \(pass\|fail\|tests\)'/, 'ios/check.sh regressed to the TAP-only grep');
});
