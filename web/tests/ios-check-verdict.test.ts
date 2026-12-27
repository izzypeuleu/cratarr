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
// `check.sh verdict <summary.json>` is the answer that was missing. This file holds it to the four shapes a
// real run produces, plus the one shape it cannot read — a check that cannot read its own input must not
// answer green.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const dir = mkdtempSync(join(tmpdir(), 'cratarr-verdict-'));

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

test('the suites are held to that verdict, not to a grep of their counts', () => {
	// The counts above are only worth anything if `run_suite` asks for the verdict: the script used to print
	// them and decide nothing. This is a wiring assertion, not a behavioural one — the five bodies above are
	// the behaviour.
	const script = readFileSync(join(repo, 'ios/check.sh'), 'utf8');
	assert.match(script, /verdict "\$summary"/, 'run_suite does not hand its summary to the verdict');
	assert.doesNotMatch(
		script,
		/wait "\$pid" \|\| fail=1\n\s+xcrun xcresulttool get test-results summary[^\n]*\n\s+\| grep/,
		'run_suite still greps its summary instead of deciding on it',
	);
});
