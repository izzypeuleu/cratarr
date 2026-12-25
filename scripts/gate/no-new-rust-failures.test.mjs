// Tests for the judge that decides whether a pure-core failure is new, on the same reasoning as the page judge's tests:
// a check that sets the gate's colour has to carry its own proof, or the next edit to it is trusted on faith.
//
// Run: node --test scripts/gate/no-new-rust-failures.test.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';

const judge = fileURLToPath(new URL('./no-new-rust-failures.mjs', import.meta.url));

const case_ = (classname, name, failed = false) =>
	`<testcase classname="${classname}" name="${name}"${failed ? `><failure message="x"/></testcase>` : '/>'}`;

function judgeReport(xml, known = '') {
	const dir = mkdtempSync(join(tmpdir(), 'no-new-rust-'));
	const reports = join(dir, 'reports');
	mkdirSync(reports);
	if (xml !== null) writeFileSync(join(reports, 'junit-pure.xml'), `<testsuite>${xml}</testsuite>`);
	const list = join(dir, 'known.txt');
	writeFileSync(list, known);
	try {
		const out = execFileSync(process.execPath, [judge, reports, list], { encoding: 'utf8', stdio: 'pipe' });
		return { status: 0, out, err: '' };
	} catch (error) {
		return { status: error.status, out: error.stdout ?? '', err: error.stderr ?? '' };
	} finally {
		rmSync(dir, { recursive: true, force: true });
	}
}

const KNOWN = 'cratarr-domain::artist_ids::no_crate_names_an_artist_as_a_number\n';

test('a listed failure and nothing else passes', () => {
	const { status, out } = judgeReport(case_('cratarr-domain::artist_ids', 'no_crate_names_an_artist_as_a_number', true), KNOWN);
	assert.equal(status, 0);
	assert.match(out, /all of them expected/);
});

test('the class and the name are read separately, not both as the class', () => {
	const { status, err } = judgeReport(case_('cratarr_rules::x', 'ok_one', true), '');
	assert.equal(status, 1);
	assert.match(err, /cratarr_rules::x::ok_one/, 'name="..." must not match inside classname="..."');
});

test('an unlisted failure fails and is named', () => {
	const { status, err } = judgeReport(case_('cratarr_rules::x', 'a_new_break', true), KNOWN);
	assert.equal(status, 1);
	assert.match(err, /a_new_break/);
});

test('a listed failure that now passes is stale, so the list can only shrink', () => {
	const { status, err } = judgeReport(case_('cratarr-domain::artist_ids', 'no_crate_names_an_artist_as_a_number'), KNOWN);
	assert.equal(status, 1);
	assert.match(err, /did not fail this time/);
});

test('an entry by bare name matches the qualified key', () => {
	const { status } = judgeReport(case_('cratarr-domain::artist_ids', 'no_crate_names_an_artist_as_a_number', true), 'no_crate_names_an_artist_as_a_number\n');
	assert.equal(status, 0);
});

test('no report at all is not a pass', () => {
	const { status, err } = judgeReport(null, KNOWN);
	assert.equal(status, 1);
	assert.match(err, /reported nothing|no JUnit report/);
});

test('a report naming no tests is not a pass', () => {
	const { status, err } = judgeReport('', KNOWN);
	assert.equal(status, 1);
	assert.match(err, /names no tests|did not fail this time/);
});

test('a flaky test counts as a failure, not as a pass', () => {
	// nextest runs the ci profile with retries = 2 and flaky-result = "fail": a test that fails once and passes on a
	// retry is recorded as <flakyFailure> inside <testcase>, with no <failure> beside it. Ignoring that shape would let
	// exactly the failures this file exists to surface pass silently.
	const xml = '<testcase classname="cratarr_rules::x" name="a_flake"><flakyFailure message="x"/></testcase>';
	const { status, err } = judgeReport(xml, '');
	assert.equal(status, 1);
	assert.match(err, /a_flake/);
});
