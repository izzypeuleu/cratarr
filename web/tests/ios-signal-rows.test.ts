// The ledger gate: a signal the UI log carries becomes a row in `ios/SPEC.md`'s `## Logged signals`
// table, or the check fails.
//
// Why this lives here: `ios/CratarrTests` runs inside the app on a simulator and cannot read the repository
// (the reason `ios-docs.test.ts` gives). This runner reads the tree from disk, and it is the runner
// `ios/check.sh` already invokes, so the guard is the same one command.
//
// Everything here is hermetic: temp dirs and a temp SPEC copy under `tmpdir()`. Nothing reads or writes
// a machine path, and nothing touches the simulator.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const tool = join(repo, 'ios', 'signal-to-row.py');
const classesPath = join(repo, 'ios', 'signal_classes.json');
const realSpec = readFileSync(join(repo, 'ios', 'SPEC.md'), 'utf8');

const run = (args) =>
	spawnSync('python3', [tool, ...args], { encoding: 'utf8', cwd: repo });

// A temp case: one `uitest-*.log` plus a copy of the real SPEC.md with an empty Logged signals table.
// The real table is removed from the copy first: two sections with the same heading would make the
// tool file into whichever comes first, and a filed row in the real table would then be invisible to
// this case's own assertions.
const realSection = /## Logged signals\n[\s\S]*?(?=\n## |\n$|$)/;
const caseDir = (logText, name = 'uitest-1234.log') => {
	const dir = mkdtempSync(join(tmpdir(), 'signal-rows-'));
	writeFileSync(join(dir, name), logText);
	const specPath = join(dir, 'SPEC.md');
	writeFileSync(
		specPath,
		realSpec.replace(realSection, '') +
			'\n## Logged signals\n\nA logged signal is a defect with a home.\n\n' +
			'| id | signature | the line the log carried | log | filed | mark |\n' +
			'|---|---|---|---|---|---|\n',
	);
	return { dir, specPath, logPath: join(dir, name) };
};

test('an unfiled signal fails the check, naming the log and the signature', () => {
	const c = caseDir('TypeError: undefined is not a function\nsomething else\n');
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 1, `expected exit 1, got ${r.status}: ${r.stderr}`);
	assert.ok(r.stdout.includes('uitest-1234.log'), `stdout does not name the log: ${r.stdout}`);
	assert.ok(r.stdout.includes('TypeError-js'), `stdout does not name the signature: ${r.stdout}`);
});

test('filing writes exactly one row and does not silence the signal', () => {
	const c = caseDir('TypeError: undefined is not a function\n');
	const before = readFileSync(c.specPath, 'utf8');
	const filed = run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(filed.status, 0, `--file exited ${filed.status}: ${filed.stderr}`);
	const after = readFileSync(c.specPath, 'utf8');
	const rows = [...after.matchAll(/^\| (NM-\d+) \| `(TypeError-js)` \|/gm)].map((m) => m[1]);
	assert.equal(rows.length, 1, `expected exactly one filed row, got ${rows.length}`);
	assert.ok(!before.includes('NM-7 |'), 'the row id filed was already present before filing');
	const recheck = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(recheck.status, 1, `a filed-but-unfixed signal must still fail --check: ${recheck.stdout}`);
	assert.ok(recheck.stdout.includes(rows[0]), `the re-check does not name the row id ${rows[0]}: ${recheck.stdout}`);
	assert.ok(recheck.stdout.includes('open'), `the re-check does not say the row is open: ${recheck.stdout}`);
});

test('a noise-marked row turns the signal green', () => {
	const c = caseDir('TypeError: undefined is not a function\n');
	run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	const spec = readFileSync(c.specPath, 'utf8').replace(
		/\| `uitest-1234\.log` \| \d{4}-\d{2}-\d{2} \| `open` \|/,
		'| `uitest-1234.log` | 2026-12-27 | `noise — measured, simulator telemetry` |',
	);
	assert.notEqual(spec, readFileSync(c.specPath, 'utf8'), 'the row carried no open mark to rewrite');
	writeFileSync(c.specPath, spec);
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 0, `a noise-marked row must be green, got ${r.status}: ${r.stdout}`);
});

test('a clean log files nothing and leaves the spec byte-identical', () => {
	const c = caseDir('Message send exceeds rate-limit threshold and will be dropped.\n');
	const before = readFileSync(c.specPath, 'utf8');
	const filed = run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(filed.status, 0, `--file on a clean log exited ${filed.status}: ${filed.stderr}`);
	assert.equal(readFileSync(c.specPath, 'utf8'), before, '--file touched the spec for a log with no signal');
	const check = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(check.status, 0, `--check on a clean log exited ${check.status}: ${check.stdout}`);
	assert.equal(readFileSync(c.specPath, 'utf8'), before, '--check touched the spec');
});

test('a fixed row is green for the log that found it and red when the signal comes back', () => {
	// A row closed with `fixed in <sha>` must not keep the check red forever: the log it was filed
	// from is history. A later log carrying the same signature is a recurrence, and that is red.
	// The row names its own log, so the comparison needs no clock and no date arithmetic.
	const c = caseDir('TypeError: undefined is not a function\n', 'uitest-1000000000.log');
	run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	// Anchor on the filed row's own log and date cells: the spec's NA-4 row also carries `open` in a
	// kind cell, and a bare replace would close that one instead.
	const filed = readFileSync(c.specPath, 'utf8').replace(
		/uitest-1000000000\.log` \| \d{4}-\d{2}-\d{2} \| `open` \|/,
		'uitest-1000000000.log` | 2026-12-27 | `fixed in c0fce835` |',
	);
	assert.notEqual(filed, readFileSync(c.specPath, 'utf8'), 'the filed row carried no open mark to close');
	writeFileSync(c.specPath, filed);
	const history = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(history.status, 0, `the log that found a fixed signal is history, got ${history.status}: ${history.stdout}`);
	writeFileSync(join(c.dir, 'uitest-1000000001.log'), 'TypeError: undefined is not a function\n');
	const again = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(again.status, 1, `a signal in a newer log must fail the check, got ${again.status}: ${again.stdout}`);
	assert.ok(again.stdout.includes('TypeError-js'), `the recurrence is not named: ${again.stdout}`);
});

test('the tool finds the spec from a working directory that is not the repo', () => {
	// `ios/check.sh` runs from `ios/` and `uitest.sh` from anywhere: a default spec path resolved against
	// the caller's cwd would read `ios/ios/SPEC.md` and fail with a clear message about the wrong file.
	// With no --spec the tool must find `ios/SPEC.md` beside itself, and the unfiled signal must still
	// be red (exit 1), not an unreadable-spec error (exit 2).
	const c = caseDir('TypeError: undefined is not a function\n');
	const r = spawnSync('python3', [tool, '--check', '--logs', c.dir], {
		encoding: 'utf8',
		cwd: c.dir,
	});
	assert.equal(r.status, 1, `expected the unfiled signal to be red (1), got ${r.status}: ${r.stderr}`);
	assert.ok(r.stdout.includes('unfiled'), `the run does not report the unfiled signal: ${r.stdout}`);
});

test('the real Logged signals table is well formed', () => {
	const section = realSpec.match(/## Logged signals\n([\s\S]*?)(?:\n## |\n$|$)/)?.[1] ?? '';
	assert.ok(section.includes('| id | signature |'), 'ios/SPEC.md has no Logged signals table');
	const rows = [
		...section.matchAll(/^\| (NM-\d+) \| `([^`]*)` \| `([^`]*)` \| `([^`]*)` \| (\S+) \| `([^`]*)` \|/gm),
	].map((m) => ({ id: m[1], label: m[2], log: m[4], date: m[5], mark: m[6] }));
	const ids = rows.map((r) => r.id);
	assert.equal(new Set(ids).size, ids.length, `duplicate row ids: ${ids.join(', ')}`);
	const classes = JSON.parse(readFileSync(classesPath, 'utf8'));
	const labels = new Set(classes.signals.map((s) => s.label));
	for (const r of rows) {
		assert.ok(labels.has(r.label), `${r.id} names signature ${r.label}, which ios/signal_classes.json has no signal for`);
		assert.match(r.log, /^uitest-\d+\.log$/, `${r.id}'s log cell is not a bare uitest log filename: ${r.log}`);
		assert.match(r.date, /^\d{4}-\d{2}-\d{2}$/, `${r.id}'s filed date is not YYYY-MM-DD: ${r.date}`);
		const marks = [
			/^open$/,
			/^fixed in [0-9a-f]{7,40}$/,
			/^noise — .+/,
		].filter((p) => p.test(r.mark));
		assert.equal(marks.length, 1, `${r.id} carries ${marks.length} recognisable marks: ${r.mark}`);
	}
});

test('every signature regex compiles and every label is unique', () => {
	const classes = JSON.parse(readFileSync(classesPath, 'utf8'));
	const labels = classes.signals.map((s) => s.label);
	assert.equal(new Set(labels).size, labels.length, `duplicate signature labels: ${labels.join(', ')}`);
	for (const s of classes.signals) new RegExp(s.regex);
	for (const n of classes.noise) new RegExp(n.regex);
});

test('the Logged signals section carries no machine material', () => {
	const section = realSpec.match(/## Logged signals\n([\s\S]*?)(?:\n## |\n$|$)/)?.[1] ?? '';
	for (const bad of ['/Users/', '~', '192.168', '.ts.net']) {
		assert.ok(!section.includes(bad), `the Logged signals section carries machine material: ${bad}`);
	}
});
